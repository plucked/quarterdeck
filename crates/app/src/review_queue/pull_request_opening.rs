use gpui::{Context, Task, Window};
use qd_github::{GitHubClient, PullRequest};

use super::ReviewQueue;
use super::open_target::OpenTarget;
use super::opening_plan::OpeningPlan;
use super::resolved_target::ResolvedTarget;
use super::selection_origin::SelectionOrigin;
use crate::listed_copy::listed_copy;
use crate::shared_cache::SharedCache;

/// A pull request being fetched from GitHub to be opened (an "Open …" row).
pub struct OpeningPullRequest {
    pub target: OpenTarget,
    pub _task: Task<()>,
}

impl ReviewQueue {
    /// Opens the search's "Open …" row at `index` (a click, or Return).
    pub(super) fn open_target_at(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.search.open_targets().get(index).cloned() else {
            return;
        };
        self.open_pull_request(target, window, cx);
    }

    /// Opens pull request `target` as [`OpeningPlan::decide`] says: one a
    /// tab shows is selected there, one the Opened group has is selected
    /// there, one a list holds without a row goes to the Opened group
    /// without a request; otherwise it is fetched from GitHub (the issue,
    /// 1 core request, then its branches and stack, 1 GraphQL request),
    /// cached, put first in the Opened group and selected. A second open
    /// replaces one still running; choosing another pull request cancels
    /// it. Once it is selected, the keys leave the search field.
    pub(super) fn open_pull_request(
        &mut self,
        target: OpenTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.startup_selection_pending = false;
        let plan = OpeningPlan::decide(&target, &self.shown_pull_requests(), &self.resolved);
        match plan {
            OpeningPlan::SelectShown(_)
            | OpeningPlan::SelectOpened(_)
            | OpeningPlan::Add(_)
            | OpeningPlan::FillPin(_) => {
                self.carry_out_opening(plan, cx);
                self.leave_search_field(window, cx);
            }
            OpeningPlan::Fetch => self.fetch_and_open(target, window, cx),
        }
    }

    /// Fetches `target` from GitHub to open it; without a client, says
    /// that GitHub is not connected.
    fn fetch_and_open(&mut self, target: OpenTarget, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(client) = self.services.github.clone() else {
            self.open_error =
                Some(format!("Could not open {}: GitHub is not connected", target.label()).into());
            cx.notify();
            return;
        };

        // Fetch it off the main thread; replacing the task drops an earlier open.
        let cache = self.services.cache.clone();
        let fetched_target = target.clone();
        self.open_error = None;
        let task = cx.spawn_in(window, async move |queue, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { fetch_opened(&client, &cache, &fetched_target) })
                .await;
            queue
                .update_in(cx, |queue, window, cx| {
                    queue.finish_opening(fetched, window, cx);
                })
                .ok();
        });
        self.opening = Some(OpeningPullRequest {
            target,
            _task: task,
        });
        cx.notify();
    }

    /// Shows what the running open fetched: where a tab shows it, in its
    /// pin when it was a pin not read yet, else in the Opened group,
    /// selected either way, the typed target remembered as that pull
    /// request; or why it could not be opened. The answer is taken through
    /// the session's finishes here, then into a copy the queue knows already
    /// (the selection, say) by [`listed_copy`], so it never undoes a merge
    /// done or known here nor, unless newer, a close.
    pub(super) fn finish_opening(
        &mut self,
        fetched: anyhow::Result<PullRequest>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(opening) = self.opening.take() else {
            return;
        };
        match fetched {
            Ok(fetched) => {
                // A merge or close here (this session, or on a known copy) outlives an answer asked before it.
                let fetched = self.services.cache.after_finishes_here(fetched);
                let pull_request = match self.known_pull_request(fetched.id) {
                    Some(known) => listed_copy(known, &fetched),
                    None => fetched,
                };
                // A renamed repository answers under its new name: the typed one now means this id.
                self.resolved.push(ResolvedTarget {
                    target: opening.target,
                    pull_request_id: pull_request.id,
                });
                self.record_opened_read(pull_request.id);
                let plan = OpeningPlan::after_fetch(pull_request, &self.shown_pull_requests());
                self.carry_out_opening(plan, cx);
                self.leave_search_field(window, cx);
            }
            Err(error) => {
                self.open_error =
                    Some(format!("Could not open {}: {error:#}", opening.target.label()).into());
            }
        }
        cx.notify();
    }

    /// Carries out an opening decided by [`OpeningPlan`].
    fn carry_out_opening(&mut self, plan: OpeningPlan, cx: &mut Context<Self>) {
        match plan {
            OpeningPlan::SelectShown(pull_request) => {
                let origin = self.origin_of_row(pull_request.id);
                self.select_pull_request(pull_request, origin, cx);
            }
            OpeningPlan::SelectOpened(id) => self.select_opened(id, cx),
            OpeningPlan::Add(pull_request) => {
                self.change_opened(|lists| lists.add_opened(pull_request.clone()), cx);
                self.select_pull_request(pull_request, SelectionOrigin::Opened, cx);
            }
            OpeningPlan::FillPin(pull_request) => {
                self.fill_pin(pull_request.clone(), cx);
                let origin = self.origin_of_row(pull_request.id);
                self.select_pull_request(pull_request, origin, cx);
            }
            OpeningPlan::Fetch => {}
        }
    }
}

/// Fetches pull request `target` (open, closed or merged) with its
/// branches, viewer review and stack membership, and caches it so its
/// files can be stored and a relaunch can show it again, by the rule of
/// [`SharedCache::cache_pull_request_read`] (a merge or close recorded on its cached row while
/// the fetch ran is kept). An issue's number is refused
/// (`GitHubError::NotAPullRequest`).
///
/// Blocking: runs on the background executor.
fn fetch_opened(
    client: &GitHubClient,
    cache: &SharedCache,
    target: &OpenTarget,
) -> anyhow::Result<PullRequest> {
    // The issue, 1 core request; then the branches and stack, 1 GraphQL request.
    let mut pull_request = client.pull_request_by_number(&target.repo, target.number)?;
    let repo = pull_request.repo.clone();
    client.fill_missing_branches(&repo, std::slice::from_mut(&mut pull_request))?;
    cache.cache_pull_request_read(pull_request)
}
