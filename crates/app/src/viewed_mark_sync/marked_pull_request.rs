use qd_github::RepoRef;

/// The pull request viewed marks are sent to, by repository and number: what
/// GitHub's node id lookup takes, and stable however the app came to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MarkedPullRequest {
    pub repo: RepoRef,
    pub number: u64,
}
