use std::time::{Duration, Instant};

use gpui::{BackgroundExecutor, Context};
use qd_github::{
    GitHubClient, GitHubError, MergeMethod, MergeOptions, MergeOutcome, PullRequestState, RepoRef,
};

use super::action_panel::{ActionPanel, ArmedAction, ConfirmedAction, PanelAction};
use super::detail_event::DetailEvent;
use super::operation_status::OperationStatus;
use super::pull_request_detail::PullRequestDetail;
use crate::display_text::{github_timestamp, unix_now};

/// Time between looks at an asynchronous merge GitHub is still running.
const MERGE_POLL_INTERVAL: Duration = Duration::from_millis(1500);
/// How long a merge is followed before the panel stops waiting for it.
const MERGE_POLL_LIMIT: Duration = Duration::from_secs(180);

impl PullRequestDetail {
    /// Opens the merge or close panel and reads GitHub's options for the
    /// shown pull request (one GraphQL request); the same panel again closes it.
    pub(super) fn toggle_action_panel(&mut self, action: PanelAction, cx: &mut Context<Self>) {
        // Switching or cancelling a panel must not drop a running operation.
        if self.action_panel().is_some_and(ActionPanel::is_working) {
            return;
        }
        if self
            .action_panel()
            .is_some_and(|panel| panel.action == action && !panel.is_working())
        {
            self.set_action_panel(None);
            cx.notify();
            return;
        }
        let (Some(pull_request), Ok(client)) =
            (self.pull_request().cloned(), self.services().github.clone())
        else {
            return;
        };
        let mut panel = ActionPanel::new(action);
        panel.task = Some(cx.spawn(async move |detail, cx| {
            let options = cx
                .background_executor()
                .spawn(async move { client.merge_options(&pull_request.repo, pull_request.number) })
                .await;
            detail
                .update(cx, |detail, cx| {
                    let can_delete = detail.can_delete_head_branch(options.as_ref().ok());
                    if let Some(panel) = detail.action_panel_mut() {
                        match options {
                            Ok(options) => {
                                panel.method = options.allowed_methods.first().copied();
                                // A merge leaves the branch to a repository that deletes it itself; a close never does.
                                panel.delete_branch = match panel.action {
                                    PanelAction::Merge => {
                                        can_delete && !options.deletes_branch_on_merge
                                    }
                                    PanelAction::Close => can_delete,
                                };
                                panel.options = Some(options);
                            }
                            Err(error) => panel.options_error = Some(format!("{error:#}").into()),
                        }
                    }
                    cx.notify();
                })
                .ok();
        }));
        self.set_action_panel(Some(panel));
        cx.notify();
    }

    /// Whether the head branch may be deleted with the action: the viewer may,
    /// it is not a fork's, and no open stack layer above is based on it.
    pub(super) fn can_delete_head_branch(&self, options: Option<&MergeOptions>) -> bool {
        let Some(options) = options else {
            return false;
        };
        let known_stack = self
            .pull_request()
            .and_then(|pr| pr.stack.as_ref())
            .map(|stack| stack.number);
        options.permissions.can_delete_head_ref
            && !options.is_cross_repository
            && options.stack_number.or(known_stack).is_none_or(|number| {
                !self.is_stack_loading()
                    && self.stack_error().is_none()
                    && self.stack().is_some_and(|stack| stack.number == number)
                    && self.current_layer_index().is_some()
            })
            && self.layer_above_head().is_none()
    }

    /// The number of an open stack layer based on the shown pull request's branch.
    pub(super) fn layer_above_head(&self) -> Option<u64> {
        let current = self.current_layer_index()?;
        let stack = self.stack()?;
        let head_ref = &stack.layers.get(current)?.head_ref;
        stack.layers[current + 1..]
            .iter()
            .find(|layer| layer.is_open && layer.base_ref == *head_ref)
            .map(|layer| layer.number)
    }

    /// Picks the merge method.
    pub(super) fn set_merge_method(&mut self, method: MergeMethod, cx: &mut Context<Self>) {
        if let Some(panel) = self.action_panel_mut() {
            panel.method = Some(method);
            panel.armed = None;
        }
        cx.notify();
    }

    /// Ticks or unticks deleting the head branch with the action.
    pub(super) fn toggle_delete_branch(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.action_panel_mut() {
            panel.delete_branch = !panel.delete_branch;
            panel.armed = None;
        }
        cx.notify();
    }

    /// Asks to confirm `action` (a first click); `None` steps back.
    pub(super) fn arm_action(&mut self, action: Option<ArmedAction>, cx: &mut Context<Self>) {
        if let Some(panel) = self.action_panel_mut() {
            panel.armed = action;
        }
        cx.notify();
    }

    /// Runs the confirmed action on GitHub: a merge (an admin merge bypasses
    /// rules), followed until GitHub finishes it, or closing; then deletes
    /// the head branch when asked. The queue refreshes after it.
    pub(super) fn run_armed_action(&mut self, cx: &mut Context<Self>) {
        let (Some(pull_request), Ok(client)) =
            (self.pull_request().cloned(), self.services().github.clone())
        else {
            return;
        };
        let may_delete =
            self.can_delete_head_branch(self.action_panel().and_then(|p| p.options.as_ref()));
        let shown_head = self.shown_head_sha.clone();
        let Some(panel) = self.action_panel_mut() else {
            return;
        };
        let Some((command, delete_branch)) = panel.confirm(shown_head.as_deref(), may_delete)
        else {
            cx.notify();
            return;
        };
        let armed = command.kind();
        let working = match armed {
            ArmedAction::Merge | ArmedAction::AdminMerge => "Merging on GitHub…",
            ArmedAction::Close => "Closing on GitHub…",
            ArmedAction::DeleteBranch => "Deleting the branch on GitHub…",
        };
        let task = cx.spawn(async move |detail, cx| {
            let repo = pull_request.repo.clone();
            let number = pull_request.number;

            // The action itself: start a merge, or close (GitHub's answer may say when it closed).
            let mut reported_finish = None;
            let started = match command {
                ConfirmedAction::Merge {
                    method,
                    head_sha,
                    bypass,
                } => {
                    let (start_client, start_repo) = (client.clone(), repo.clone());
                    cx.background_executor()
                        .spawn(async move {
                            start_client.start_merge(&start_repo, number, method, &head_sha, bypass)
                        })
                        .await
                }
                // The pull request is finished already; only the branch goes.
                ConfirmedAction::DeleteBranch => Ok(MergeOutcome::Merged),
                ConfirmedAction::Close => {
                    let (close_client, close_repo) = (client.clone(), repo.clone());
                    cx.background_executor()
                        .spawn(async move { close_client.close_pull_request(&close_repo, number) })
                        .await
                        // A closed pull request is finished the way a merged one is.
                        .map(|closed_at| {
                            reported_finish = closed_at;
                            MergeOutcome::Merged
                        })
                }
            };

            // GitHub merges in the background: follow it until it says how it ended.
            let outcome =
                follow_merge(&client, &repo, number, started, cx.background_executor()).await;

            // When it finished: GitHub's time for a close, else now (a merge's answer names none).
            let finished_at = reported_finish.unwrap_or_else(|| github_timestamp(unix_now()));

            // The branch goes once the pull request is merged or closed (not while queued).
            let mut branch_error = None;
            if let Some(branch) = delete_branch
                && matches!(outcome, Ok(MergeOutcome::Merged))
            {
                let branch_client = client.clone();
                if let Err(error) = cx
                    .background_executor()
                    .spawn(async move { branch_client.delete_branch(&repo, &branch) })
                    .await
                {
                    branch_error = Some(format!("{error:#}"));
                }
            }

            detail
                .update(cx, |detail, cx| {
                    let progress = action_result(armed, &outcome, branch_error.as_deref());
                    let is_done = matches!(progress, OperationStatus::Done(_));
                    if let Some(panel) = detail.panel_for_operation(pull_request.id) {
                        panel.progress = progress;
                        panel.armed = None;
                    }
                    if let Some(state) = finished_state(armed, &outcome) {
                        detail.record_finished_state(pull_request.id, state, finished_at, cx);
                    }
                    if is_done {
                        cx.emit(DetailEvent::PullRequestChanged(pull_request.id));
                    }
                    cx.notify();
                })
                .ok();
        });
        if let Some(panel) = self.action_panel_mut() {
            panel.progress = OperationStatus::Working(working.into());
            panel.task = Some(task);
        }
        cx.notify();
    }
}

impl PullRequestDetail {
    /// A merge or close done here is pull request `id`'s state from now on,
    /// stamped with its finish time (its `updated_at`), so a lagging list
    /// copy is never newer: the shown copy takes both, and the queue is told.
    fn record_finished_state(
        &mut self,
        id: u64,
        state: PullRequestState,
        finished_at: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(shown) = self.pull_request.as_mut().filter(|shown| shown.id == id) {
            shown.state = state;
            shown.updated_at.clone_from(&finished_at);
        }
        cx.emit(DetailEvent::PullRequestFinished {
            id,
            state,
            finished_at,
        });
    }
}

/// Follows a merge GitHub runs in the background (`outcome` pending) until
/// GitHub says how it ended, for at most [`MERGE_POLL_LIMIT`]; any other
/// outcome passes through.
async fn follow_merge(
    client: &GitHubClient,
    repo: &RepoRef,
    number: u64,
    mut outcome: Result<MergeOutcome, GitHubError>,
    executor: &BackgroundExecutor,
) -> Result<MergeOutcome, GitHubError> {
    let started = Instant::now();
    while let Ok(MergeOutcome::Pending { uuid }) = &outcome {
        if started.elapsed() > MERGE_POLL_LIMIT {
            break;
        }
        executor.timer(MERGE_POLL_INTERVAL).await;
        let (poll_client, poll_repo, uuid) = (client.clone(), repo.clone(), uuid.clone());
        outcome = executor
            .spawn(async move { poll_client.merge_outcome(&poll_repo, number, &uuid) })
            .await;
    }
    outcome
}

/// What the panel says after `armed` ended with `outcome`.
fn action_result(
    armed: ArmedAction,
    outcome: &Result<MergeOutcome, GitHubError>,
    branch_error: Option<&str>,
) -> OperationStatus {
    let branch_note = branch_error
        .map(|error| format!(" The branch could not be deleted: {error}"))
        .unwrap_or_default();
    match (armed, outcome) {
        (ArmedAction::DeleteBranch, Ok(_)) => match branch_error {
            Some(error) => {
                OperationStatus::Failed(format!("The branch could not be deleted: {error}").into())
            }
            None => OperationStatus::Done("Branch deleted.".into()),
        },
        (ArmedAction::Close, Ok(_)) => {
            OperationStatus::Done(format!("Closed.{branch_note}").into())
        }
        (ArmedAction::Merge | ArmedAction::AdminMerge, Ok(MergeOutcome::Merged)) => {
            OperationStatus::Done(format!("Merged.{branch_note}").into())
        }
        (ArmedAction::Merge | ArmedAction::AdminMerge, Ok(MergeOutcome::Enqueued)) => {
            OperationStatus::Done(
                "Added to the merge queue; it merges when the queue reaches it.".into(),
            )
        }
        (ArmedAction::Merge | ArmedAction::AdminMerge, Ok(MergeOutcome::Pending { .. })) => {
            OperationStatus::Done(
                "GitHub is still merging; refresh later to see the result.".into(),
            )
        }
        (ArmedAction::Merge | ArmedAction::AdminMerge, Ok(MergeOutcome::Failed(message))) => {
            OperationStatus::Failed(format!("GitHub did not merge it: {message}").into())
        }
        (_, Err(error)) => OperationStatus::Failed(format!("{error:#}").into()),
    }
}

/// The state a finished action leaves the pull request in: merged after a
/// merge GitHub reports merged, closed after a close; nothing for a merge
/// still running, queued or refused, a failure, or a branch deletion.
fn finished_state(
    armed: ArmedAction,
    outcome: &Result<MergeOutcome, GitHubError>,
) -> Option<PullRequestState> {
    match (armed, outcome) {
        (ArmedAction::Merge | ArmedAction::AdminMerge, Ok(MergeOutcome::Merged)) => {
            Some(PullRequestState::Merged)
        }
        (ArmedAction::Close, Ok(_)) => Some(PullRequestState::Closed),
        (
            ArmedAction::Merge | ArmedAction::AdminMerge,
            Ok(MergeOutcome::Pending { .. } | MergeOutcome::Enqueued | MergeOutcome::Failed(_)),
        )
        | (ArmedAction::DeleteBranch, _)
        | (_, Err(_)) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a merge GitHub finished or a close changes the state.
    #[test]
    fn finished_state_follows_the_outcome() {
        let merged = Ok(MergeOutcome::Merged);
        assert_eq!(
            finished_state(ArmedAction::Merge, &merged),
            Some(PullRequestState::Merged)
        );
        assert_eq!(
            finished_state(ArmedAction::AdminMerge, &merged),
            Some(PullRequestState::Merged)
        );
        assert_eq!(
            finished_state(ArmedAction::Close, &merged),
            Some(PullRequestState::Closed)
        );
        assert_eq!(
            finished_state(ArmedAction::Merge, &Ok(MergeOutcome::Enqueued)),
            None
        );
        assert_eq!(finished_state(ArmedAction::DeleteBranch, &merged), None);
        let refused = Err(GitHubError::Api {
            status: 500,
            body: String::new(),
        });
        assert_eq!(finished_state(ArmedAction::Merge, &refused), None);
    }
}
