use qd_cache::ReviewScope;
use qd_github::{GitHubClient, PullRequest};

use super::review_target::ReviewTarget;
use crate::viewed_mark_sync::MarkedPullRequest;

/// Where a viewed mark goes besides the local database: also to GitHub, or
/// nowhere else, and why. Every mark is saved locally; all variants but
/// `AlsoGitHub` stay local only.
pub enum ViewedMarkDestination<'a> {
    /// Settings → GitHub → Viewed files is off.
    SettingOff,
    /// No GitHub client: the app runs on cached data.
    Offline,
    /// A combined review: its files are not attributed to one layer.
    CombinedReview,
    /// The marks are not those of the shown pull request (a switch in progress).
    NotShown,
    /// Also to GitHub, on this pull request, with this client.
    AlsoGitHub {
        client: &'a GitHubClient,
        pull_request: MarkedPullRequest,
    },
}

impl<'a> ViewedMarkDestination<'a> {
    /// Decides where marks of `scope` go, given the setting
    /// (`is_marking_on_github`), the client (`Err` without one), what the
    /// files are of (`target`) and the shown pull request. Only a single
    /// pull request (or stack layer) whose own marks are shown goes to GitHub.
    pub fn decide(
        is_marking_on_github: bool,
        github: Result<&'a GitHubClient, &String>,
        scope: &ReviewScope,
        target: &ReviewTarget,
        shown: Option<&PullRequest>,
    ) -> Self {
        match (is_marking_on_github, github, scope, target, shown) {
            (false, _, _, _, _) => Self::SettingOff,
            (true, Err(_), _, _, _) => Self::Offline,
            (true, Ok(_), ReviewScope::CombinedLayers { .. }, _, _)
            | (
                true,
                Ok(_),
                ReviewScope::PullRequest(_),
                ReviewTarget::AwaitingStack | ReviewTarget::Combined(_),
                _,
            ) => Self::CombinedReview,
            (true, Ok(client), ReviewScope::PullRequest(id), ReviewTarget::Layer, Some(shown))
                if shown.id == *id =>
            {
                Self::AlsoGitHub {
                    client,
                    pull_request: MarkedPullRequest {
                        repo: shown.repo.clone(),
                        number: shown.number,
                    },
                }
            }
            (true, Ok(_), ReviewScope::PullRequest(_), ReviewTarget::Layer, _) => Self::NotShown,
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::RepoRef;

    use super::*;
    use crate::pull_request_detail::review_target::CombinedRange;
    use crate::pull_request_detail::tests::cached_review::pull_request;

    fn repo() -> RepoRef {
        RepoRef {
            owner: "acme".into(),
            name: "app".into(),
        }
    }

    /// A single pull request whose marks are shown goes to GitHub when the
    /// setting is on and a client exists.
    #[test]
    fn single_pull_request_goes_to_github() {
        let client = GitHubClient::new("unused");
        let shown = pull_request(7, "v1");
        let destination = ViewedMarkDestination::decide(
            true,
            Ok(&client),
            &ReviewScope::PullRequest(7),
            &ReviewTarget::Layer,
            Some(&shown),
        );
        assert!(matches!(
            destination,
            ViewedMarkDestination::AlsoGitHub { pull_request, .. }
                if pull_request == MarkedPullRequest { repo: shown.repo.clone(), number: 7 }
        ));
    }

    /// The setting, a missing client, a combined review or another pull
    /// request each keep the mark local.
    #[test]
    fn everything_else_stays_local() {
        let client = GitHubClient::new("unused");
        let offline = "offline".to_owned();
        let shown = pull_request(7, "v1");
        let single = ReviewScope::PullRequest(7);
        let combined_scope = ReviewScope::CombinedLayers {
            repo: repo(),
            first_number: 5,
            last_number: 7,
        };
        let combined_target = ReviewTarget::Combined(CombinedRange {
            repo: repo(),
            base_sha: "base".into(),
            head_sha: "head".into(),
            first_number: 5,
            last_number: 7,
            first_index: 0,
            last_index: 2,
        });
        let layer = ReviewTarget::Layer;
        let decide = ViewedMarkDestination::decide;

        assert!(matches!(
            decide(false, Ok(&client), &single, &layer, Some(&shown)),
            ViewedMarkDestination::SettingOff
        ));
        assert!(matches!(
            decide(true, Err(&offline), &single, &layer, Some(&shown)),
            ViewedMarkDestination::Offline
        ));
        assert!(matches!(
            decide(
                true,
                Ok(&client),
                &combined_scope,
                &combined_target,
                Some(&shown)
            ),
            ViewedMarkDestination::CombinedReview
        ));
        assert!(matches!(
            decide(
                true,
                Ok(&client),
                &single,
                &ReviewTarget::AwaitingStack,
                Some(&shown)
            ),
            ViewedMarkDestination::CombinedReview
        ));
        assert!(matches!(
            decide(
                true,
                Ok(&client),
                &ReviewScope::PullRequest(8),
                &layer,
                Some(&shown)
            ),
            ViewedMarkDestination::NotShown
        ));
        assert!(matches!(
            decide(true, Ok(&client), &single, &layer, None),
            ViewedMarkDestination::NotShown
        ));
    }
}
