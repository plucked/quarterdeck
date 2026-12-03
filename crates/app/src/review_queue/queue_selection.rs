use gpui::{App, Context};
use qd_cache::{DetailScrollPosition, QueueTab, ReviewQueueViewState};
use qd_github::PullRequest;

use super::ReviewQueue;
use super::queue_row::QueueRow;
use super::restore_candidate::RestoreCandidate;
use super::restore_phase::RestorePhase;
use super::saved_selection_lookup::SavedSelectionLookup;
use super::selection_origin::SelectionOrigin;
use super::selection_restore::SelectionRestore;
use super::startup_selection::StartupSelection;
use crate::listed_copy::copy_after_read;
use crate::ui_state::UiStateRecorder;

/// A selection saved before the last relaunch, not yet matched to the lists.
pub struct PendingRestore {
    pub pull_request_id: u64,
    pub detail_scroll: DetailScrollPosition,
}

impl PendingRestore {
    /// The selection in `saved` to restore, when one was saved.
    pub fn from_saved(saved: &ReviewQueueViewState) -> Option<Self> {
        saved.selected_pull_request_id.map(|pull_request_id| Self {
            pull_request_id,
            detail_scroll: saved.detail_scroll,
        })
    }
}

impl ReviewQueue {
    /// Selects the pull request of the shown list at `index` for the user:
    /// shows it from the top and records the new selection (as pinned when
    /// only the pins hold it). A pin not read yet is not selectable.
    pub(super) fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(pull_request) = self
            .shown_pull_requests()
            .selectable_at(self.tab(), index)
            .cloned()
        else {
            return;
        };
        let origin = self.origin_of_row(pull_request.id);
        self.select_pull_request(pull_request, origin, cx);
    }

    /// Selects `pull_request` for the user, unless it is already selected.
    pub(super) fn select_pull_request(
        &mut self,
        pull_request: PullRequest,
        origin: SelectionOrigin,
        cx: &mut Context<Self>,
    ) {
        self.startup_selection_pending = false;
        if self.selected.as_ref().map(|selected| selected.id) == Some(pull_request.id) {
            return;
        }
        // A choice by the user replaces whatever was being restored or opened.
        self.pending_restore = None;
        self.opening_layer = None;
        self.layer_error = None;
        self.opening = None;
        self.open_error = None;
        self.pin_notice = None;
        self.set_selected(Some(pull_request), origin, None, cx);
        self.scroll_to_selection();
        self.record_view_state(cx);
    }

    /// Fills an empty launch from Mine after saved-selection restoration has had its chance.
    pub(super) fn select_startup_default(&mut self, phase: RestorePhase, cx: &mut Context<Self>) {
        if !self.startup_selection_pending {
            return;
        }
        // A cached selection may disappear on the first refresh; keep the fallback ready until then.
        let selection = StartupSelection::decide(
            self.selected.as_ref(),
            self.pending_restore
                .as_ref()
                .map(|pending| pending.pull_request_id),
            phase,
            &self.lists.authored,
            &self.trees,
        );
        let repo = match &selection {
            StartupSelection::Wait => return,
            StartupSelection::Complete => {
                self.startup_selection_pending = false;
                return;
            }
            StartupSelection::Stack(key) => key.repo.clone(),
            StartupSelection::PullRequest(index) => self.lists.authored[*index].repo.clone(),
        };

        // Use the same navigation as a user choice, with the selected repository visible.
        self.startup_selection_pending = false;
        self.show_tab(QueueTab::Authored, cx);
        if self.is_repository_collapsed(&repo) {
            self.toggle_repository_group(&repo, cx);
        }
        match selection {
            StartupSelection::Stack(key) => self.open_stack(&key, cx),
            // The index is Mine's whole list, which a typed search may narrow on screen.
            StartupSelection::PullRequest(index) => {
                let pull_request = self.lists.authored[index].clone();
                self.select_pull_request(pull_request, SelectionOrigin::Listed, cx);
            }
            StartupSelection::Wait | StartupSelection::Complete => {}
        }
        // These helpers also serve explicit clicks; only an automatic pick keeps waiting.
        self.startup_selection_pending = phase.is_provisional();
    }

    /// Shows `pull_request` (or nothing) in the detail pane, at `restore`
    /// once its files load when given.
    pub(super) fn set_selected(
        &mut self,
        pull_request: Option<PullRequest>,
        origin: SelectionOrigin,
        restore: Option<DetailScrollPosition>,
        cx: &mut Context<Self>,
    ) {
        // Another pull request has had nothing asked for in the running refresh.
        self.refreshed_version = self.refreshed_version.after_selecting(
            self.selected.as_ref().map(|selected| selected.id),
            pull_request.as_ref().map(|pull_request| pull_request.id),
        );
        self.selected.clone_from(&pull_request);
        self.selection_origin = origin;
        let path = pull_request
            .as_ref()
            .and_then(|request| self.trees.review_path(request));
        self.detail().update(cx, |detail, cx| {
            detail.show_queue_selection(pull_request, restore, path, cx);
        });
        cx.notify();
    }

    /// Takes `read`, a direct read of the selected pull request, into the
    /// selection by [`copy_after_read`] (never undoing a merge or, unless
    /// newer, a close known here), its origin kept; nothing when another
    /// pull request is selected or the read changes nothing.
    pub(super) fn take_read_into_selection(&mut self, read: &PullRequest, cx: &mut Context<Self>) {
        let copy = self
            .selected
            .as_ref()
            .filter(|selected| selected.id == read.id)
            .and_then(|selected| copy_after_read(selected, read));
        if let Some(copy) = copy {
            let origin = self.selection_origin;
            self.set_selected(Some(copy), origin, None, cx);
        }
    }

    /// Matches the selection saved before the relaunch: in the lists, among
    /// the opened ones, the pinned ones, or at launch also among cached pull requests in no
    /// list (a stack layer opened from the map). Selects it with its scroll position, keeps
    /// waiting for the refreshed lists (or, for a pin not read yet, for the
    /// read of the pins asking for it), or drops it.
    pub(super) fn restore_selection(&mut self, phase: RestorePhase, cx: &mut Context<Self>) {
        let Some(pending) = &self.pending_restore else {
            return;
        };
        let lookup = SavedSelectionLookup::find(
            &self.lists,
            pending.pull_request_id,
            phase,
            &self.pinned_read.awaited,
        );
        // Only one in no list at launch is read from the cache (a stack layer opened from the map).
        let cached_alone = matches!(lookup, SavedSelectionLookup::CachedAlone)
            .then(|| {
                self.services
                    .cache
                    .lock()
                    .pull_request(pending.pull_request_id)
                    .ok()
                    .flatten()
            })
            .flatten();
        let (candidate, origin) = match lookup {
            SavedSelectionLookup::Listed(listed) => {
                (RestoreCandidate::Found(listed), SelectionOrigin::Listed)
            }
            SavedSelectionLookup::Opened(opened) => {
                (RestoreCandidate::Found(opened), SelectionOrigin::Opened)
            }
            SavedSelectionLookup::Pinned(pinned) => {
                (RestoreCandidate::Found(pinned), SelectionOrigin::Pinned)
            }
            SavedSelectionLookup::PinBeingRead => {
                (RestoreCandidate::PinBeingRead, SelectionOrigin::Pinned)
            }
            SavedSelectionLookup::CachedAlone => (
                cached_alone
                    .as_ref()
                    .map_or(RestoreCandidate::Missing, RestoreCandidate::Found),
                SelectionOrigin::StackLayer,
            ),
            SavedSelectionLookup::Missing => (RestoreCandidate::Missing, SelectionOrigin::Listed),
        };
        match SelectionRestore::decide(candidate, phase) {
            SelectionRestore::Select(pull_request) => {
                // The detail scroll waits for the files; the list scrolls to the row now.
                let pull_request = pull_request.clone();
                let restore = Some(pending.detail_scroll);
                self.pending_restore = None;
                self.set_selected(Some(pull_request), origin, restore, cx);
                self.scroll_to_selection();
            }
            SelectionRestore::WaitForRefresh | SelectionRestore::WaitForPinRead => {}
            SelectionRestore::Abandon => {
                self.pending_restore = None;
                self.record_view_state(cx);
            }
        }
    }

    /// Records the tab, selection and detail scroll as UI state. A
    /// selection or scroll still waiting to be restored is recorded as saved,
    /// so a relaunch before it resolves does not lose it.
    pub fn record_view_state(&self, cx: &mut App) {
        let selected_pull_request_id = self
            .selected
            .as_ref()
            .map(|pull_request| pull_request.id)
            .or(self
                .pending_restore
                .as_ref()
                .map(|pending| pending.pull_request_id));
        let detail_scroll = self.pending_restore.as_ref().map_or_else(
            || self.detail().read(cx).scroll_position(),
            |pending| pending.detail_scroll,
        );
        UiStateRecorder::record_review_queue_view_state(
            cx,
            ReviewQueueViewState {
                selected_pull_request_id,
                detail_scroll,
                tab: self.tab(),
                sidebar: self.sidebar_visibility(),
            },
        );
    }

    /// Scrolls the sidebar to the selected pull request's row, if the shown tab has it.
    pub(super) fn scroll_to_selection(&self) {
        let Some(selected_id) = self.selected.as_ref().map(|selected| selected.id) else {
            return;
        };
        let list = self.shown_list();
        let row = self
            .rows()
            .iter()
            .position(|row| {
                if let QueueRow::Layer { key, entry, .. } = row {
                    return self
                        .trees
                        .group(key)
                        .and_then(|tree| tree.entries.get(*entry))
                        .is_some_and(|node| self.is_selected(&key.repo, node.number));
                }
                if let QueueRow::Opened(index) = row {
                    return self
                        .lists
                        .opened
                        .get(*index)
                        .is_some_and(|opened| opened.id == selected_id);
                }
                row.pull_request_index().is_some_and(|index| {
                    list.get(index)
                        .is_some_and(|pull_request| pull_request.id == selected_id)
                })
            })
            .or_else(|| {
                // A folded stack still has a selectable header to reveal.
                let selected = self.selected.as_ref()?;
                let key = self.trees.key(&selected.repo, selected.number)?;
                self.rows().iter().position(
                    |row| matches!(row, QueueRow::StackHeader(group) if &group.key == key),
                )
            });
        if let Some(row) = row {
            self.queue_list().scroll_to_reveal_item(row);
        }
    }
}
