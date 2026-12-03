use qd_github::RepoRef;

/// A pull request the viewer pinned to the queue's Pinned tab: user data,
/// kept across launches, never expired and kept when the cache is cleared.
/// It names the pull request by its GitHub id (the search and issues id the
/// queue's lists use) and, so it can be read again when its cached row is
/// gone, by repository and number. The order of a list of pins is the
/// order they were pinned in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedPullRequest {
    pub id: u64,
    pub repo: RepoRef,
    pub number: u64,
}
