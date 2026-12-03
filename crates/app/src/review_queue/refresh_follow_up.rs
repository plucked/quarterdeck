use super::github_access::GitHubAccess;
use super::refresh_outcome::RefreshOutcome;
use super::refreshed_version::RefreshedVersion;
use super::selection_origin::SelectionOrigin;

/// What a finished queue refresh asks GitHub next, decided once per refresh
/// after its hold is recorded: the listed stacks' layers, and the commits of
/// the pull request on screen, whatever the selection's origin. A refresh
/// reloads a pull request only for a newer `updated_at`, which comes from a
/// search index that can lag behind a push, and a pull request in no list
/// (a stack layer, a finished or an opened one) gets no newer one at all;
/// so the shown one's commits are asked for on every successful refresh:
/// one conditional request, free when the pull request is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshFollowUp {
    /// The refresh failed, GitHub asked to wait, or there is no client
    /// (cached data only): nothing is asked.
    Nothing,
    /// Check the listed stacks (each conditional). The shown commits need no
    /// request: nothing is selected, or the refresh brought a newer
    /// `updated_at`, whose showing asks for them already.
    Stacks,
    /// Check the listed stacks and re-check the shown pull request's commits.
    StacksAndShownRevision,
}

impl RefreshFollowUp {
    /// Decides from the access to GitHub, how the refresh ended, where the
    /// selection came from (`None`: nothing selected) and what the refresh
    /// did to its version.
    pub fn decide(
        access: GitHubAccess,
        outcome: RefreshOutcome,
        selection: Option<SelectionOrigin>,
        version: RefreshedVersion,
    ) -> Self {
        match (access, outcome, selection, version) {
            (GitHubAccess::CachedOnly | GitHubAccess::Throttled, _, _, _)
            | (GitHubAccess::Client, RefreshOutcome::Failed, _, _) => Self::Nothing,
            (GitHubAccess::Client, RefreshOutcome::Succeeded, None, _)
            | (GitHubAccess::Client, RefreshOutcome::Succeeded, Some(_), RefreshedVersion::Newer) => {
                Self::Stacks
            }
            (
                GitHubAccess::Client,
                RefreshOutcome::Succeeded,
                Some(
                    SelectionOrigin::Listed
                    | SelectionOrigin::StackLayer
                    | SelectionOrigin::Finished
                    | SelectionOrigin::Opened
                    | SelectionOrigin::Pinned,
                ),
                RefreshedVersion::Unchanged,
            ) => Self::StacksAndShownRevision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every origin.
    const ORIGINS: [SelectionOrigin; 5] = [
        SelectionOrigin::Listed,
        SelectionOrigin::StackLayer,
        SelectionOrigin::Finished,
        SelectionOrigin::Opened,
        SelectionOrigin::Pinned,
    ];

    /// Every origin re-checks a selection whose version the refresh did not
    /// change: listed with the same `updated_at` (a lagging search index, or
    /// a selection restored from the cache that the lists still show), a
    /// stack layer in no list (also what a cached selection restored at
    /// launch outside the lists is), a pull request finished here, and one
    /// opened by number (the refresh never fetches it).
    #[test]
    fn every_origin_rechecks_an_unchanged_version() {
        for origin in ORIGINS {
            assert_eq!(
                RefreshFollowUp::decide(
                    GitHubAccess::Client,
                    RefreshOutcome::Succeeded,
                    Some(origin),
                    RefreshedVersion::Unchanged
                ),
                RefreshFollowUp::StacksAndShownRevision,
                "{origin:?}"
            );
        }
    }

    /// A newer `updated_at` already asks for the commits, and nothing
    /// selected has none to ask: only the stacks are checked.
    #[test]
    fn stacks_only_when_the_shown_commits_need_no_request() {
        for origin in ORIGINS {
            assert_eq!(
                RefreshFollowUp::decide(
                    GitHubAccess::Client,
                    RefreshOutcome::Succeeded,
                    Some(origin),
                    RefreshedVersion::Newer
                ),
                RefreshFollowUp::Stacks
            );
        }
        for version in [RefreshedVersion::Unchanged, RefreshedVersion::Newer] {
            assert_eq!(
                RefreshFollowUp::decide(
                    GitHubAccess::Client,
                    RefreshOutcome::Succeeded,
                    None,
                    version
                ),
                RefreshFollowUp::Stacks
            );
        }
    }

    /// A failed refresh, or a throttled or missing client, asks nothing at all.
    #[test]
    fn failure_throttling_or_no_client_ask_nothing() {
        for version in [RefreshedVersion::Unchanged, RefreshedVersion::Newer] {
            for selection in [None, Some(SelectionOrigin::Listed)] {
                for (access, outcome) in [
                    (GitHubAccess::Client, RefreshOutcome::Failed),
                    (GitHubAccess::Throttled, RefreshOutcome::Succeeded),
                    (GitHubAccess::CachedOnly, RefreshOutcome::Succeeded),
                ] {
                    assert_eq!(
                        RefreshFollowUp::decide(access, outcome, selection, version),
                        RefreshFollowUp::Nothing,
                        "{access:?} {outcome:?}"
                    );
                }
            }
        }
    }
}
