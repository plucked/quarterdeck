use gpui::{Context, Window};
use qd_cache::QueueTab;
use qd_github::PullRequestState;

use super::ReviewQueue;
use super::selection_origin::SelectionOrigin;
use crate::app_commands::{
    FindInDiff, MarkViewedAndNext, NextFile, NextLayer, PreviousFile, PreviousLayer, Refresh,
    ShowAuthored, ShowOthers, ShowPinned, ShowReviewRequested, ToggleFileTree, TogglePin,
    ToggleSidebar, ToggleStackReview,
};
use crate::pull_request_detail::{DetailEvent, PullRequestDetail};

impl ReviewQueue {
    /// Handles the detail pane's events: its scrolling (saved), a layer it
    /// opens, a pull request it reviewed, merged or closed, a changed review target
    /// (the sidebar's stack highlight), a stored brief (the sidebar's marks).
    pub(super) fn on_detail_event(&mut self, event: &DetailEvent, cx: &mut Context<Self>) {
        match event {
            DetailEvent::Scrolled => self.record_view_state(cx),
            DetailEvent::OpenQueueLayer { repo, number } => self.open_tree_layer(repo, *number, cx),
            DetailEvent::OpenLayer(request) => self.open_layer(request, cx),
            DetailEvent::PullRequestChanged(id) => {
                // Keep it in view after the refresh drops it from the lists.
                if self.selected_pull_request().is_some_and(|pr| pr.id == *id) {
                    self.selection_origin = SelectionOrigin::Finished;
                }
                self.refresh(cx);
            }
            DetailEvent::PullRequestFinished {
                id,
                state,
                finished_at,
            } => self.on_pull_request_finished(*id, *state, finished_at, cx),
            DetailEvent::TargetChanged => cx.notify(),
            DetailEvent::BriefStored => self.load_brief_index(cx),
            DetailEvent::ViewedProgressChanged {
                pull_request_id,
                viewed_count,
                diff_stats,
            } => {
                let id = *pull_request_id;
                let stats = *diff_stats;
                let stats_changed = self.loaded_diff_stats.insert(id, stats) != Some(stats);
                self.viewed_counts.insert(id, *viewed_count);
                if stats_changed {
                    let updates = std::collections::HashMap::from([(id, stats)]);
                    self.fetched.apply_diff_stats(&updates);
                    self.lists.apply_diff_stats(&updates);
                    let cache = self.services.cache.clone();
                    cx.background_executor()
                        .spawn(async move {
                            let _ = cache.lock().set_diff_stats(id, stats);
                        })
                        .detach();
                }
                cx.notify();
            }
        }
    }

    /// A merge or close done here finished, maybe after another pull
    /// request was picked meanwhile (a merge is followed for minutes): pull
    /// request `id` takes the new state and `finished_at` as its
    /// `updated_at` wherever it is known (its rows, its Opened and pinned
    /// copies (saved), the selection when it is that one, its cached row),
    /// so the rows and the header say Merged or Closed as the Actions panel
    /// does, and a lagging list copy is never newer. The session's record
    /// of finishes ([`crate::shared_cache::SharedCache::record_finish`])
    /// keeps it for every direct read answering later (a layer's fetch, an
    /// opening by number, a re-read, the pins' read, a Brief's layer read),
    /// cached row or not. A read of the pins in flight no longer takes its
    /// answer for it; a re-read of it as an opened pull request in flight
    /// is dropped.
    pub(super) fn on_pull_request_finished(
        &mut self,
        id: u64,
        state: PullRequestState,
        finished_at: &str,
        cx: &mut Context<Self>,
    ) {
        // Remembered for the session: every direct read is taken through it, cached row or not.
        self.services.cache.record_finish(id, state, finished_at);
        // A read of the pins or the Opened group asked before this finish is dropped.
        self.pinned_read.awaited.remove(&id);
        self.opened_read.drop_read_of(id);
        // Every copy in memory, by id; the opened and pinned lists are saved when they hold one.
        let copies = self.fetched.mark_finished(id, state, finished_at);
        self.lists.mark_finished(id, state, finished_at);
        if let Some(selected) = self.selected.as_mut().filter(|selected| selected.id == id) {
            selected.state = state;
            finished_at.clone_into(&mut selected.updated_at);
        }
        if copies.is_opened_changed {
            self.save_opened(cx);
        }
        if copies.is_pinned_changed {
            self.save_pinned(cx);
        }
        self.update_shown_lists();
        self.rebuild_rows();

        // The cached row too, so a relaunch shows it finished (written before the next refresh).
        let cache = self.services.cache.clone();
        let finished_at = finished_at.to_owned();
        self.finished_write_task = Some(cx.spawn(async move |_, cx| {
            let written = cx
                .background_executor()
                .spawn(async move { cache.lock().set_finished_state(id, state, &finished_at) })
                .await;
            if let Err(error) = written {
                eprintln!("finished pull request: state not cached: {error:#}");
            }
        }));
        cx.notify();
    }

    /// Handles the Refresh action (cmd-r, View menu): a refresh by hand,
    /// which also reads again the pins GitHub did not find this session.
    pub(super) fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.pinned_read.not_found.clear();
        cx.notify();
        self.refresh(cx);
    }

    /// Handles the `ShowAuthored` action (cmd-1): shows the viewer's own pull requests.
    pub(super) fn on_show_authored(
        &mut self,
        _: &ShowAuthored,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_tab(QueueTab::Authored, cx);
    }

    /// Handles the `ShowReviewRequested` action (cmd-2): shows the review requests.
    pub(super) fn on_show_review_requested(
        &mut self,
        _: &ShowReviewRequested,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_tab(QueueTab::ReviewRequested, cx);
    }

    /// Handles the `ShowOthers` action (cmd-3): shows others' pull requests.
    pub(super) fn on_show_others(
        &mut self,
        _: &ShowOthers,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_tab(QueueTab::Others, cx);
    }

    /// Handles the `ShowPinned` action (cmd-4): shows the pinned pull requests.
    pub(super) fn on_show_pinned(
        &mut self,
        _: &ShowPinned,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_tab(QueueTab::Pinned, cx);
    }

    /// Handles the `TogglePin` action (`p`): pins or unpins the selected
    /// pull request (with a combined stack review, the selected layer).
    pub(super) fn on_toggle_pin(&mut self, _: &TogglePin, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_selected_pin(cx);
    }

    /// Opens Find in the current file from anywhere in the main window.
    pub(super) fn on_find_in_diff(
        &mut self,
        _: &FindInDiff,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.detail()
            .update(cx, |detail, cx| detail.open_diff_find(window, cx));
    }

    /// Handles the `NextFile` action (`]`): scrolls the detail to the next shown file.
    pub(super) fn on_next_file(&mut self, _: &NextFile, _: &mut Window, cx: &mut Context<Self>) {
        self.detail()
            .update(cx, PullRequestDetail::reveal_next_file);
    }

    /// Handles the `PreviousFile` action (`[`): scrolls the detail to the previous shown file.
    pub(super) fn on_previous_file(
        &mut self,
        _: &PreviousFile,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.detail()
            .update(cx, PullRequestDetail::reveal_previous_file);
    }

    /// Handles the `MarkViewedAndNext` action (`v`): marks the file at the
    /// top viewed and moves to the next unviewed one.
    pub(super) fn on_mark_viewed_and_next(
        &mut self,
        _: &MarkViewedAndNext,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.detail()
            .update(cx, PullRequestDetail::mark_current_viewed_and_advance);
    }

    /// Handles the `ToggleSidebar` action (ctrl-cmd-s): shows or hides the lists.
    pub(super) fn on_toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sidebar(cx);
    }

    /// Handles the `ToggleFileTree` action (cmd-b): shows or hides the side panel with the file tree.
    pub(super) fn on_toggle_file_tree(
        &mut self,
        _: &ToggleFileTree,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.detail().read(cx).is_focus_mode() {
            self.detail()
                .update(cx, PullRequestDetail::toggle_file_tree);
        }
    }

    /// Handles the `NextLayer` action (`}`): shows the stack layer above.
    pub(super) fn on_next_layer(&mut self, _: &NextLayer, _: &mut Window, cx: &mut Context<Self>) {
        self.detail().update(cx, PullRequestDetail::open_next_layer);
    }

    /// Handles the `PreviousLayer` action (`{`): shows the stack layer below.
    pub(super) fn on_previous_layer(
        &mut self,
        _: &PreviousLayer,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.detail()
            .update(cx, PullRequestDetail::open_previous_layer);
    }

    /// Handles the `ToggleStackReview` action (`c`): one layer or combined layers.
    pub(super) fn on_toggle_stack_review(
        &mut self,
        _: &ToggleStackReview,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.detail()
            .update(cx, PullRequestDetail::toggle_review_mode);
    }
}
