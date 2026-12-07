use qd_cache::PinnedPullRequest;
use qd_github::{PullRequest, PullRequestState, User};

/// The stand-in for a pin whose pull request is not known (its cached row
/// went with Clear cache): only the pin's id, repository and number, open,
/// with its GitHub link; its row says `owner/name#number` until the next
/// refresh reads it again. Never written to the cache.
pub fn pin_placeholder(pin: &PinnedPullRequest) -> PullRequest {
    PullRequest {
        id: pin.id,
        number: pin.number,
        repo: pin.repo.clone(),
        title: String::new(),
        body: None,
        author: User {
            login: String::new(),
            avatar_url: String::new(),
        },
        html_url: format!(
            "https://github.com/{}/pull/{}",
            pin.repo.full_name(),
            pin.number
        ),
        draft: false,
        state: PullRequestState::Open,
        created_at: String::new(),
        updated_at: String::new(),
        labels: Vec::new(),
        stack: None,
        branches: None,
        viewer_review: None,
        diff_stats: None,
    }
}
