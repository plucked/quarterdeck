use std::time::{Duration, Instant};

use gpui::{Context, Window};
use qd_github::GitHubClient;

use super::ReviewQueue;
use super::activation_refresh::ActivationRefresh;
use super::fetch_queue_lists::{
    FetchedOthers, OwnLists, RefreshInput, fetch_and_cache_others, fetch_own_lists, fill_stacks,
    known_details,
};
use super::github_access::GitHubAccess;
use super::hidden_branches::without_hidden_branches;
use super::keep_known_states::keep_known_states;
use super::pinned_reread::PinnedReread;
use super::queue_lists::QueueLists;
use super::refresh_follow_up::RefreshFollowUp;
use super::refresh_outcome::RefreshOutcome;
use super::refresh_progress::RefreshProgress;
use super::refresh_status::RefreshStatus;
use super::refresh_throttle::RefreshThrottle;
use super::refreshed_version::RefreshedVersion;
use super::restore_phase::RestorePhase;
use super::selection_after_refresh::SelectionAfterRefresh;
use super::selection_origin::SelectionOrigin;
use crate::app_settings::AppSettings;
use crate::listed_copy::listed_copy;
use crate::pull_request_detail::PullRequestDetail;

impl ReviewQueue {
    /// Fetches the lists and the stacks of their pull requests from GitHub,
    /// caches and shows them (the viewer's own first, then others' in the
    /// watched repositories), removes cached data unused for longer than the
    /// cache TTL, then arms the next timed refresh. One refresh runs at a
    /// time: asked for during one, it runs once that one finishes.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        // A refresh in flight finishes first: two would send their requests at once.
        if matches!(self.refresh_status, RefreshStatus::Refreshing) {
            self.is_refresh_requested = true;
            return;
        }

        // Any refresh moves the timed one: it is re-armed when this one finishes.
        self.auto_refresh_task = None;

        // Without a client there is nothing to refresh; say why.
        let Some(client) = self.client_for_refresh(cx) else {
            return;
        };
        let cache = self.services.cache.clone();
        let ttl = AppSettings::cache_ttl(cx).duration();
        let mut input = self.refresh_input();

        // Nothing has asked GitHub for the shown commits in this refresh yet.
        let initial_steps = 3 + u32::try_from(input.watched.len()).unwrap_or(u32::MAX);
        let progress = RefreshProgress::start(initial_steps);
        self.refreshed_version = RefreshedVersion::Unchanged;
        self.others_tab_mut().set_error(None);
        self.refresh_status = RefreshStatus::Refreshing;
        self.refresh_progress = Some(progress.clone());
        self.start_refresh_tick(progress.clone(), cx);
        cx.notify();
        // A merge or close done here is cached before the lists that may still list it open.
        let finished_write = self.finished_write_task.take();
        self.refresh_task = Some(cx.spawn(async move |queue, cx| {
            if let Some(finished_write) = finished_write {
                finished_write.await;
            }

            // The viewer's own lists and every stack first, off the main thread
            // (every call blocks), so they show without waiting for others'.
            let own_client = client.clone();
            let own_cache = cache.clone();
            let own_progress = progress.clone();

            let known_details = std::mem::take(&mut input.known_details);
            let own = cx
                .background_executor()
                .spawn(async move {
                    fetch_own_lists(&own_client, &own_cache, known_details, &own_progress)
                })
                .await;
            let own = match own {
                Ok(own) => own,
                Err(error) => {
                    queue
                        .update(cx, |queue, cx| {
                            queue.finish_refresh(Some(&error), RefreshThrottle::NotThrottled, cx);
                        })
                        .ok();
                    return;
                }
            };

            if queue
                .update(cx, |queue, cx| queue.show_own_lists(own, cx))
                .is_err()
            {
                return;
            }

            // Then others' pull requests, cached; then drop what has not been used within the TTL.
            let others_progress = progress.clone();
            let others = cx
                .background_executor()
                .spawn(async move {
                    fetch_and_cache_others(&client, &cache, &input, ttl, &others_progress)
                })
                .await;

            // Show the result and arm the next refresh; a closed view simply drops it.
            queue
                .update(cx, |queue, cx| match others {
                    Ok(others) => queue.show_others(others, cx),
                    Err(error) => {
                        queue.finish_refresh(Some(&error), RefreshThrottle::NotThrottled, cx);
                    }
                })
                .ok();
        }));
    }

    /// The client a refresh asks GitHub with; without one, the status says
    /// why and there is nothing to refresh.
    fn client_for_refresh(&mut self, cx: &mut Context<Self>) -> Option<GitHubClient> {
        match &self.services.github {
            Ok(client) => Some(client.clone()),
            Err(reason) => {
                self.refresh_status = RefreshStatus::Failed(reason.clone().into());
                self.restore_selection(RestorePhase::Unavailable, cx);
                self.select_startup_default(RestorePhase::Unavailable, cx);
                cx.notify();
                None
            }
        }
    }

    /// What a refresh starts from: the watched repositories and what the
    /// lists know now.
    fn refresh_input(&self) -> RefreshInput {
        RefreshInput {
            watched: self.others_tab().watched().to_vec(),
            known_details: known_details(&self.fetched),
            known_others: self.fetched.others.clone(),
            others_synced_until: self.others_tab().synced_until().clone(),
        }
    }

    /// Shows the viewer's refreshed own lists, with the stacks just read
    /// filled into the Others list known so far; the refresh goes on.
    pub(super) fn show_own_lists(&mut self, own: OwnLists, cx: &mut Context<Self>) {
        if let Some(error) = &own.details_error {
            eprintln!("branches and stacks: keeping the last known ones: {error}");
        }
        let mut others = self.fetched.others.clone();
        fill_stacks(&mut others, &own.details);
        self.replace_lists(
            QueueLists {
                authored: own.authored,
                review_requested: own.review_requested,
                reviewed: own.reviewed,
                others,
                opened: self.fetched.opened.clone(),
                pinned: self.fetched.pinned.clone(),
                pin_placeholders: self.fetched.pin_placeholders.clone(),
            },
            cx,
        );
        self.backfill_diff_stats(cx);
    }

    /// Shows others' refreshed pull requests and ends the refresh.
    pub(super) fn show_others(&mut self, others: FetchedOthers, cx: &mut Context<Self>) {
        self.others_tab_mut().set_error(others.error);
        self.others_tab_mut().set_synced_until(others.synced_until);
        let lists = QueueLists {
            authored: std::mem::take(&mut self.fetched.authored),
            review_requested: std::mem::take(&mut self.fetched.review_requested),
            reviewed: std::mem::take(&mut self.fetched.reviewed),
            others: others.pull_requests,
            opened: std::mem::take(&mut self.fetched.opened),
            pinned: std::mem::take(&mut self.fetched.pinned),
            pin_placeholders: std::mem::take(&mut self.fetched.pin_placeholders),
        };
        self.replace_lists(lists, cx);
        self.finish_refresh(None, others.throttle, cx);
        self.backfill_diff_stats(cx);
    }

    /// Ends a refresh: says why it failed (`failure`), holds the next one
    /// back while GitHub refuses requests (`throttle`, or the failure's:
    /// until a used-up budget refills, as long as GitHub asked, or a minute
    /// when it did not say), reads again the pins no list holds
    /// (`PinnedReread`), settles the saved selection and the startup pick
    /// (a saved pin not read yet waits for that read), asks what
    /// `RefreshFollowUp` says (and, when it asks anything, re-reads an
    /// opened selection not read this session), then runs a refresh asked
    /// for meanwhile or arms the timed one.
    fn finish_refresh(
        &mut self,
        failure: Option<&anyhow::Error>,
        throttle: RefreshThrottle,
        cx: &mut Context<Self>,
    ) {
        // The outcome.
        self.refresh_tick_task = None;
        self.refresh_progress = None;
        let outcome = if let Some(error) = failure {
            self.refresh_status = RefreshStatus::Failed(format!("{error:#}").into());
            RefreshOutcome::Failed
        } else {
            self.refresh_status = RefreshStatus::Idle;
            RefreshOutcome::Succeeded
        };

        // Record when it finished, and how long GitHub refuses requests.
        let now = Instant::now();
        self.refresh_schedule.record_finished(now);
        let throttle =
            throttle.or(failure.map_or(RefreshThrottle::NotThrottled, RefreshThrottle::of_failure));
        if let Some(wait) = throttle.hold() {
            self.hold_refreshes_until(now + wait, cx);
        }

        // What to ask next: never while GitHub asks to wait, which would only fail.
        let access = GitHubAccess::at(&self.services.github, &self.refresh_schedule, now);

        // The pins no fetched list holds are read again (merged ones never),
        // before the saved selection is looked for: a pin not read yet waits for it.
        let pins_to_read =
            PinnedReread::targets(access, outcome, &self.fetched, &self.pinned_read.not_found);
        self.reread_pins(pins_to_read, cx);

        // The selection the outcome settles.
        let phase = match outcome {
            RefreshOutcome::Failed => RestorePhase::Unavailable,
            RefreshOutcome::Succeeded => RestorePhase::Refreshed,
        };
        self.restore_selection(phase, cx);
        self.select_startup_default(phase, cx);

        let follow_up = RefreshFollowUp::decide(
            access,
            outcome,
            self.selected.as_ref().map(|_| self.selection_origin),
            self.refreshed_version,
        );
        match follow_up {
            RefreshFollowUp::Nothing => {}
            RefreshFollowUp::Stacks => self.refresh_stacks(cx),
            RefreshFollowUp::StacksAndShownRevision => {
                self.refresh_stacks(cx);
                self.detail()
                    .update(cx, PullRequestDetail::recheck_shown_revision);
            }
        }

        // An opened selection not read this session (restored at launch) is read once now.
        match follow_up {
            RefreshFollowUp::Nothing => {}
            RefreshFollowUp::Stacks | RefreshFollowUp::StacksAndShownRevision => {
                self.reread_selected_opened(cx);
            }
        }

        // A refresh asked for meanwhile runs now, unless GitHub refuses requests: then the timer runs it.
        let runs_requested =
            std::mem::take(&mut self.is_refresh_requested) && !self.refresh_schedule.is_held(now);
        if runs_requested {
            self.refresh(cx);
        } else {
            self.schedule_next_refresh(cx);
        }
        cx.notify();
    }

    /// Polls `progress` lightly while refreshing and redraws only when the
    /// `(completed, total)` step counts advance; stops as soon as refresh ends.
    fn start_refresh_tick(&mut self, progress: RefreshProgress, cx: &mut Context<Self>) {
        self.refresh_tick_task = Some(cx.spawn(async move |queue, cx| {
            let mut last_seen = progress.snapshot();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let current = progress.snapshot();
                let keep_running = queue
                    .update(cx, |queue, cx| {
                        let active = matches!(queue.refresh_status, RefreshStatus::Refreshing);
                        if active && current != last_seen {
                            last_seen = current;
                            cx.notify();
                        }
                        active
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    /// Holds the refreshes on their own back until `until` (GitHub asked to
    /// wait: a refresh, or the read of the pins after one, was throttled)
    /// and moves the timed refresh already armed to the end of the hold.
    /// While a refresh runs none is armed; its end arms the timer with the
    /// hold.
    pub(super) fn hold_refreshes_until(&mut self, until: Instant, cx: &mut Context<Self>) {
        self.refresh_schedule.hold_until(until);
        if self.auto_refresh_task.is_some() {
            self.schedule_next_refresh(cx);
        }
    }

    /// Starts the timer for the next refresh: an interval after the last
    /// one, or once GitHub allows requests again. A failed refresh is retried
    /// on the same timer, not sooner.
    pub(super) fn schedule_next_refresh(&mut self, cx: &mut Context<Self>) {
        let delay = self.refresh_schedule.delay_until_next(Instant::now());

        self.auto_refresh_task = Some(cx.spawn(async move |queue, cx| {
            // Sleep until the deadline, then refresh; a closed view simply drops it.
            cx.background_executor().timer(delay).await;
            queue.update(cx, Self::refresh).ok();
        }));
    }

    /// Refreshes a stale queue when the window becomes active.
    pub(super) fn on_window_activation_changed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Deactivation needs nothing; only coming back to the window counts.
        if !window.is_window_active() {
            return;
        }
        match self
            .refresh_schedule
            .decide_on_activation(&self.refresh_status, Instant::now())
        {
            ActivationRefresh::Refresh => self.refresh(cx),
            ActivationRefresh::NotDue | ActivationRefresh::AlreadyRefreshing => {}
        }
    }

    /// Replaces the lists after a refresh (or a change of the hidden branch
    /// rules), keeping the selection where the pull request is still shown
    /// (or was opened from a stack or by number, or is pinned). An opened
    /// pull request a tab now shows leaves the Opened group, one a list
    /// holds without a row stays there in the list's version; a pinned one
    /// a list holds takes the list's version (each saved when that changed).
    pub(super) fn replace_lists(&mut self, mut fetched: QueueLists, cx: &mut Context<Self>) {
        // A merge or close known here outlives a lagging list's open copy, in the rows too.
        keep_known_states(&mut fetched, &self.fetched);
        // The pins a list holds take its copy (no request), a known merge kept.
        let pinned_changed = fetched.reconcile_pinned();
        self.hidden_branch_rules = AppSettings::hidden_branch_rules(cx).to_vec();
        let lists = without_hidden_branches(&fetched, &self.hidden_branch_rules);
        // Drop cached in-memory diff stats for any PR whose git revision changed.
        for pull_request in fetched.iter() {
            let new_rev = pull_request
                .branches
                .as_ref()
                .and_then(|b| b.revision.as_ref());
            let old_rev = self
                .fetched
                .find_by_id(pull_request.id)
                .and_then(|old| old.branches.as_ref())
                .and_then(|b| b.revision.as_ref());
            if new_rev.is_some() && old_rev.is_some() && new_rev != old_rev {
                self.loaded_diff_stats.remove(&pull_request.id);
            }
        }
        self.fetched = fetched;
        let refreshed = self
            .selected
            .as_ref()
            .and_then(|selected| lists.find_by_id(selected.id))
            .cloned();
        // A pinned selection picked from a list stays selected once the lists drop it.
        let origin = match (self.selection_origin, &self.selected) {
            (SelectionOrigin::Listed, Some(selected)) => {
                SelectionOrigin::of_row(&lists, selected.id)
            }
            (origin, _) => origin,
        };
        let selection =
            SelectionAfterRefresh::decide(self.selected.is_some(), origin, refreshed.as_ref());
        if pinned_changed {
            self.save_pinned(cx);
        }
        let lists_changed = self.lists != lists;
        self.lists = lists;
        // Relative date filters can change the sidebar even when GitHub returns identical lists.
        let others_changed = self.update_shown_lists();

        // What the tabs show now decides which opened ones leave the group.
        let opened_changed = self.reconcile_opened(cx);
        if opened_changed {
            self.update_search();
        }
        if lists_changed {
            self.trees = super::queue_trees::QueueTrees::build(self.lists.iter(), &self.stacks);
            self.request_author_avatars(cx);
        }
        if lists_changed || others_changed || opened_changed {
            self.rebuild_rows();
        }

        // The detail pane checks whether the selected review needs new files.
        match selection {
            SelectionAfterRefresh::Cleared => {
                if self.selected.is_some() {
                    self.set_selected(None, SelectionOrigin::Listed, None, cx);
                    self.record_view_state(cx);
                }
            }
            SelectionAfterRefresh::Unchanged => {
                self.selection_origin = origin;
                self.sync_review_path(cx);
            }
            SelectionAfterRefresh::Refreshed(pull_request) => {
                // A lagging list never undoes a merge or close known here.
                let pull_request = match &self.selected {
                    Some(known) => listed_copy(known, pull_request),
                    None => pull_request.clone(),
                };
                // A newer `updated_at` (of the copy kept) makes the detail ask for the commits itself.
                self.refreshed_version = self
                    .refreshed_version
                    .after_listing(self.selected.as_ref(), &pull_request);
                // An opened one a list holds without a row stays the opened one.
                let origin = match self.lists.find_opened(pull_request.id) {
                    Some(_) => SelectionOrigin::Opened,
                    None => SelectionOrigin::Listed,
                };
                self.set_selected(Some(pull_request), origin, None, cx);
            }
        }

        // Lists arrive in stages, and local filters also rebuild them; neither settles startup.
        self.restore_selection(RestorePhase::Refreshing, cx);
        self.select_startup_default(RestorePhase::Refreshing, cx);
        cx.notify();
    }
}
