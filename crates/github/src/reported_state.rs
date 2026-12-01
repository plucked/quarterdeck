use std::cmp::Ordering;

use crate::{ListingDecision, PullRequest, PullRequestState};

/// A pull request's state as one source reported it, with that source's
/// `updated_at` (GitHub's ISO 8601 text, which orders as text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedState<'source> {
    pub state: PullRequestState,
    pub updated_at: &'source str,
}

impl<'source> ReportedState<'source> {
    /// What `pull_request` says.
    pub fn of(pull_request: &'source PullRequest) -> Self {
        Self {
            state: pull_request.state,
            updated_at: &pull_request.updated_at,
        }
    }

    /// What to keep when a list (the search index, the Others sync)
    /// reports `listed` for a pull request `known` already: a list lags
    /// behind GitHub, so it never undoes a merge (merged is final), and it
    /// turns a closed pull request open again only with a newer
    /// `updated_at` (a reopen; a lagging copy is older or the same, as a
    /// merge or close done here is stamped with its finish time).
    /// Otherwise the list's copy is newer news. A direct read of the pull
    /// request (its issue) is taken as it is, without this.
    pub fn after_listing(known: Self, listed: Self) -> ListingDecision {
        let listed_age = listed.updated_at.cmp(known.updated_at);
        match (known.state, listed.state, listed_age) {
            (PullRequestState::Merged, _, _)
            | (
                PullRequestState::Closed,
                PullRequestState::Open,
                Ordering::Less | Ordering::Equal,
            ) => ListingDecision::KeepKnown,
            (PullRequestState::Closed, PullRequestState::Open, Ordering::Greater)
            | (
                PullRequestState::Open,
                PullRequestState::Open | PullRequestState::Closed | PullRequestState::Merged,
                _,
            )
            | (PullRequestState::Closed, PullRequestState::Closed | PullRequestState::Merged, _) => {
                ListingDecision::TakeListed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reported(state: PullRequestState, updated_at: &str) -> ReportedState<'_> {
        ReportedState { state, updated_at }
    }

    /// A list that still has a merged pull request open keeps it merged
    /// (and its `updated_at`), however new its copy.
    #[test]
    fn merged_is_final() {
        for listed_at in ["t1", "t2", "t3"] {
            assert_eq!(
                ReportedState::after_listing(
                    reported(PullRequestState::Merged, "t2"),
                    reported(PullRequestState::Open, listed_at)
                ),
                ListingDecision::KeepKnown
            );
        }
    }

    /// A lagging open copy (older than or as old as the close's stamp)
    /// keeps a closed one closed; a newer one (a reopen) opens it.
    #[test]
    fn closed_opens_only_with_a_newer_copy() {
        let closed = reported(PullRequestState::Closed, "t2");
        for lagging in ["t1", "t2"] {
            assert_eq!(
                ReportedState::after_listing(closed, reported(PullRequestState::Open, lagging)),
                ListingDecision::KeepKnown
            );
        }
        assert_eq!(
            ReportedState::after_listing(closed, reported(PullRequestState::Open, "t3")),
            ListingDecision::TakeListed
        );
    }

    /// An open one takes what the list says.
    #[test]
    fn open_takes_the_list() {
        assert_eq!(
            ReportedState::after_listing(
                reported(PullRequestState::Open, "t2"),
                reported(PullRequestState::Merged, "t1")
            ),
            ListingDecision::TakeListed
        );
    }
}
