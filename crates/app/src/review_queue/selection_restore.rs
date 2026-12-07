use qd_github::PullRequest;

use super::restore_candidate::RestoreCandidate;
use super::restore_phase::RestorePhase;

/// What to do with a selection saved before the last relaunch.
#[derive(Debug, PartialEq, Eq)]
pub enum SelectionRestore<'found> {
    /// The pull request was found: select it.
    Select(&'found PullRequest),
    /// Not found yet; it may appear once the lists are refreshed.
    WaitForRefresh,
    /// A pin not read yet, while the read of the pins asks for it: decided
    /// again when that read lands.
    WaitForPinRead,
    /// Not in the refreshed lists either (merged, closed, review done): drop it.
    Abandon,
}

impl<'found> SelectionRestore<'found> {
    /// Decides from what the lookup found (in a list, cached on its own, a
    /// pin being read, nothing) and which lists were searched. A pin not
    /// read yet that no read asks for (none started, it failed, or it did
    /// not bring it) counts as not found.
    pub fn decide(candidate: RestoreCandidate<'found>, phase: RestorePhase) -> Self {
        match (candidate, phase) {
            (RestoreCandidate::Found(pull_request), _) => Self::Select(pull_request),
            (RestoreCandidate::PinBeingRead, _) => Self::WaitForPinRead,
            (RestoreCandidate::Missing, RestorePhase::Cached | RestorePhase::Refreshing) => {
                Self::WaitForRefresh
            }
            (RestoreCandidate::Missing, RestorePhase::Refreshed | RestorePhase::Unavailable) => {
                Self::Abandon
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qd_github::{RepoRef, User};

    fn pull_request(id: u64) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "a".into(),
                name: "b".into(),
            },
            title: String::new(),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: qd_github::PullRequestState::Open,
            created_at: String::new(),
            updated_at: String::new(),
            branches: None,
            viewer_review: None,
            diff_stats: None,
            labels: Vec::new(),
            stack: None,
        }
    }

    /// A saved pull request that was found is selected.
    #[test]
    fn found_pull_request_is_selected() {
        let found = pull_request(2);
        assert_eq!(
            SelectionRestore::decide(RestoreCandidate::Found(&found), RestorePhase::Cached),
            SelectionRestore::Select(&found)
        );
    }

    /// A pull request missing from the cached lists waits for the refresh.
    #[test]
    fn missing_from_cache_waits_for_refresh() {
        assert_eq!(
            SelectionRestore::decide(RestoreCandidate::Missing, RestorePhase::Cached),
            SelectionRestore::WaitForRefresh
        );
    }

    /// A pull request missing from the refreshed lists is abandoned.
    #[test]
    fn missing_after_refresh_is_abandoned() {
        assert_eq!(
            SelectionRestore::decide(RestoreCandidate::Missing, RestorePhase::Refreshed),
            SelectionRestore::Abandon
        );
    }

    /// A missing saved selection stops waiting when GitHub cannot refresh this launch.
    #[test]
    fn missing_offline_selection_is_abandoned() {
        assert_eq!(
            SelectionRestore::decide(RestoreCandidate::Missing, RestorePhase::Unavailable),
            SelectionRestore::Abandon
        );
    }

    /// A pin not read yet waits for the read asking for it in every phase,
    /// the refreshed one too.
    #[test]
    fn a_pin_being_read_waits_for_the_read() {
        for phase in [
            RestorePhase::Cached,
            RestorePhase::Refreshing,
            RestorePhase::Refreshed,
        ] {
            assert_eq!(
                SelectionRestore::decide(RestoreCandidate::PinBeingRead, phase),
                SelectionRestore::WaitForPinRead
            );
        }
    }
}
