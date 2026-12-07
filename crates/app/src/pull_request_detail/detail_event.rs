use super::layer_request::LayerRequest;

/// What the detail view tells the view that owns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailEvent {
    /// The pane scrolled; its position is worth saving.
    Scrolled,
    /// The user asked to show another layer of the shown stack.
    OpenLayer(LayerRequest),
    /// Navigate within the branch-derived queue tree.
    OpenQueueLayer {
        repo: qd_github::RepoRef,
        number: u64,
    },
    /// A merge, close or submitted review may change queue membership.
    PullRequestChanged(u64),
    /// A merge or close done here finished: the pull request with `id` is
    /// in `state` now, since `finished_at` (GitHub's time for a close, the
    /// local time for a merge, as GitHub writes times; its `updated_at`
    /// from now on); sent before `PullRequestChanged`.
    PullRequestFinished {
        id: u64,
        state: qd_github::PullRequestState,
        finished_at: String,
    },
    /// The files shown are of another target (one layer or combined
    /// layers); the sidebar marks a stack under combined review.
    TargetChanged,
    /// A brief was written and stored; the sidebar marks pull requests
    /// that have one.
    BriefStored,
    /// Viewed file progress or loaded diff counts changed for a pull request;
    /// the sidebar updates its background progress fill and metrics live.
    ViewedProgressChanged {
        pull_request_id: u64,
        viewed_count: usize,
        diff_stats: qd_github::PullRequestDiffStats,
    },
}
