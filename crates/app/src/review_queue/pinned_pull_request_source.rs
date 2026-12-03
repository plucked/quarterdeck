use qd_github::{GitHubClient, GitHubError, PullRequest, RepoRef};

/// Where reading the pins asks: a pull request by repository and number
/// (its issue), then the branches, viewer review and stack of those read.
/// GitHub answers in the app ([`GitHubClient`]); the tests of
/// [`super::read_pinned::read_pinned`] answer with values of their own, so
/// what it does with throttles and failures is checked without a network.
pub trait PinnedPullRequestSource {
    /// Pull request `number` of `repo`, as GitHub's issue has it.
    fn pull_request_by_number(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Result<PullRequest, GitHubError>;

    /// Fills in the branches, viewer review and stack of `pull_requests`
    /// (all of `repo`) that lack them.
    fn fill_missing_branches(
        &self,
        repo: &RepoRef,
        pull_requests: &mut [PullRequest],
    ) -> Result<(), GitHubError>;
}

impl PinnedPullRequestSource for GitHubClient {
    fn pull_request_by_number(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Result<PullRequest, GitHubError> {
        GitHubClient::pull_request_by_number(self, repo, number)
    }

    fn fill_missing_branches(
        &self,
        repo: &RepoRef,
        pull_requests: &mut [PullRequest],
    ) -> Result<(), GitHubError> {
        GitHubClient::fill_missing_branches(self, repo, pull_requests)
    }
}
