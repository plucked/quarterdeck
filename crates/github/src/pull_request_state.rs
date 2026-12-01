/// Whether a pull request is open, closed (without merging) or merged.
/// Read from the issue shape of the search and issues APIs (`state` and
/// `pull_request.merged_at`) for the queue, and from GraphQL's `state` for
/// the Actions panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestState {
    Open,
    Closed,
    Merged,
}
