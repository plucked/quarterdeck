use std::time::Instant;

use gpui::{Context, SharedString};
use qd_cache::PullRequestListKey;
use qd_github::{PullRequest, RepoRef};

use super::ReviewQueue;
use super::pin_toggle::PinToggle;
use super::read_pinned::{PinnedReading, read_pinned};
use super::selection_origin::SelectionOrigin;
use crate::ui_state::UiStateRecorder;

impl ReviewQueue {
    /// Why the last pin was refused, while it shows.
    pub(super) fn pin_notice(&self) -> Option<&SharedString> {
        self.pin_notice.as_ref()
    }

    /// The pull request with id `id` as the queue knows it: from a fetched
    /// list, the pins, the Opened group, or the selection (a stack layer
    /// read on its own).
    pub(super) fn known_pull_request(&self, id: u64) -> Option<&PullRequest> {
        self.fetched
            .find_by_id(id)
            .or_else(|| self.fetched.find_pinned(id))
            .or_else(|| self.fetched.find_opened(id))
            .or_else(|| self.selected.as_ref().filter(|selected| selected.id == id))
    }

    /// Pull request `number` of `repo` as the queue knows it (as
    /// [`Self::known_pull_request`]); a stack layer's row asks.
    pub(super) fn known_pull_request_by_number(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Option<&PullRequest> {
        let is_it = |pull_request: &&PullRequest| {
            pull_request.number == number && pull_request.repo.is_same_as(repo)
        };
        self.fetched
            .find_by_number(repo, number)
            .or_else(|| self.fetched.pinned.iter().find(is_it))
            .or_else(|| self.fetched.opened.iter().find(is_it))
            .or_else(|| self.selected.as_ref().filter(is_it))
    }

    /// Pins or unpins pull request `id` (a row's pin button).
    pub(super) fn toggle_pin(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(pull_request) = self.known_pull_request(id).cloned() {
            self.toggle_pin_of(&pull_request, cx);
        }
    }

    /// Pins or unpins the selected pull request (`p`). With a stack's
    /// combined review shown, that is the selected layer the review runs
    /// up to, as the detail's header names it.
    pub(super) fn toggle_selected_pin(&mut self, cx: &mut Context<Self>) {
        if let Some(selected) = self.selected.clone() {
            self.toggle_pin_of(&selected, cx);
        }
    }

    /// Pins `pull_request` last in the Pinned tab, or unpins it, as
    /// [`PinToggle::decide`] says; at the cap nothing changes and the
    /// sidebar says to unpin one first. A pinned opened pull request leaves
    /// the Opened group (the Pinned tab shows it). The selection stays as
    /// it is, also when it is the one unpinned. Saved.
    fn toggle_pin_of(&mut self, pull_request: &PullRequest, cx: &mut Context<Self>) {
        // The pins live in `fetched` and `lists` alike (no rule or filter narrows them).
        match self.fetched.toggle_pin(pull_request) {
            PinToggle::RefusedAtCap => {
                self.pin_notice = Some(PinToggle::refusal_text().into());
                cx.notify();
                return;
            }
            PinToggle::Pin | PinToggle::Unpin => {}
        }
        self.pin_notice = None;
        self.show_changed_pins(cx);
    }

    /// Fills the pin of `pull_request` (a pin not read yet, just fetched to
    /// be opened) with it, at once rather than at the next refresh; saved.
    pub(super) fn fill_pin(&mut self, pull_request: PullRequest, cx: &mut Context<Self>) {
        if self.fetched.update_pinned(pull_request) {
            self.show_changed_pins(cx);
        }
    }

    /// After the pins changed in `fetched`: the shown lists take them, the
    /// pins are saved, an opened one now pinned leaves the Opened group, and
    /// the tabs show the result.
    fn show_changed_pins(&mut self, cx: &mut Context<Self>) {
        self.lists.pinned.clone_from(&self.fetched.pinned);
        self.lists
            .pin_placeholders
            .clone_from(&self.fetched.pin_placeholders);
        self.save_pinned(cx);
        self.reconcile_opened(cx);
        self.update_shown_lists();
        self.rebuild_rows();
        self.request_author_avatars(cx);
        cx.notify();
    }

    /// Saves the pins (user data, through the batched UI state writes) and
    /// the pinned pull requests' rows as the cache's `pinned` list (which
    /// keeps them from expiring; placeholders are not written), each cache
    /// write after the one before, so the last list written is the newest.
    pub(super) fn save_pinned(&mut self, cx: &mut Context<Self>) {
        UiStateRecorder::record_pinned_pull_requests(cx, self.fetched.pins());
        let previous = self.pinned_write_task.take();
        let cache = self.services.cache.clone();
        let pinned = self.fetched.pinned_to_cache();
        self.pinned_write_task = Some(cx.spawn(async move |_, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let written = cx
                .background_executor()
                .spawn(async move {
                    cache
                        .lock()
                        .replace_list(PullRequestListKey::PINNED, &pinned)
                })
                .await;
            if let Err(error) = written {
                eprintln!("pinned pull requests: rows not cached: {error:#}");
            }
        }));
    }

    /// After a refresh: reads again the pins `PinnedReread::targets`
    /// names (none a fetched list holds, none merged, nothing while GitHub
    /// asks to wait or without a client) on the background executor; the
    /// answer lands in [`Self::apply_pinned_reading`]. A later refresh's
    /// read replaces one still running.
    pub(super) fn reread_pins(&mut self, targets: Vec<PullRequest>, cx: &mut Context<Self>) {
        if targets.is_empty() {
            return;
        }
        let Ok(client) = self.services.github.clone() else {
            return;
        };
        let cache = self.services.cache.clone();
        self.pinned_read_task = Some(cx.spawn(async move |queue, cx| {
            let reading = cx
                .background_executor()
                .spawn(async move { read_pinned(&client, &cache, &targets) })
                .await;
            queue
                .update(cx, |queue, cx| queue.apply_pinned_reading(reading, cx))
                .ok();
        }));
    }

    /// Takes what reading the pins brought: each pull request read replaces
    /// its pinned copy as GitHub has it (a direct read: its state as is),
    /// unless it was unpinned or a list took it meanwhile; the selection
    /// takes it when it is that one; a throttle holds the refresh schedule;
    /// a failure keeps the last copy (stderr).
    pub(super) fn apply_pinned_reading(&mut self, reading: PinnedReading, cx: &mut Context<Self>) {
        if let Some(wait) = reading.throttle.hold() {
            self.refresh_schedule.hold_until(Instant::now() + wait);
        }
        if let Some(error) = &reading.error {
            eprintln!("pinned pull requests: keeping the last known: {error}");
        }

        // The pinned copies no list holds take what was read.
        let mut is_changed = false;
        for pull_request in reading.pull_requests {
            let is_listed = self.fetched.find_by_id(pull_request.id).is_some();
            let is_current = self
                .fetched
                .find_pinned(pull_request.id)
                .is_some_and(|pinned| pinned == &pull_request);
            if is_listed || is_current || !self.fetched.update_pinned(pull_request.clone()) {
                continue;
            }
            is_changed = true;
            // The selection shows it too when it is that one.
            if self
                .selected
                .as_ref()
                .is_some_and(|selected| selected.id == pull_request.id)
            {
                let origin = self.selection_origin;
                self.set_selected(Some(pull_request), origin, None, cx);
            }
        }
        if is_changed {
            self.show_changed_pins(cx);
        }
    }

    /// The origin of selecting `id` from a row: listed when a regular list
    /// holds it, pinned when only the pins do (so a refresh keeps it).
    pub(super) fn origin_of_row(&self, id: u64) -> SelectionOrigin {
        SelectionOrigin::of_row(&self.fetched, id)
    }
}
