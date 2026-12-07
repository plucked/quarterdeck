use std::collections::HashSet;

use qd_github::{PullRequest, PullRequestState};

use super::github_access::GitHubAccess;
use super::queue_lists::QueueLists;
use super::refresh_outcome::RefreshOutcome;

/// What a successful queue refresh does for one pinned pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinnedReread {
    /// A fetched list (Mine, To review, reviewed, Others before its
    /// filters) holds it: it took that list's copy, no request.
    FromList,
    /// Merged: a merge is final, so nothing is asked.
    Final,
    /// GitHub answered 404 or 410 for it this session (the repository
    /// deleted, access lost): asking again is unlikely to work, so it is
    /// not read until a refresh by hand (cmd-r) or a new pin; its row says
    /// so.
    NotFound,
    /// In no list and not merged (open, closed, or a placeholder whose row
    /// went): read again, 1 core request, plus its repository's share of
    /// one GraphQL branch lookup.
    Read,
}

impl PinnedReread {
    /// Decides for `pinned`, given what the refresh fetched and the pins
    /// GitHub did not find this session (`not_found`).
    pub fn of(pinned: &PullRequest, fetched: &QueueLists, not_found: &HashSet<u64>) -> Self {
        let is_not_found = not_found.contains(&pinned.id);
        match (fetched.find_by_id(pinned.id), pinned.state, is_not_found) {
            (Some(_), _, _) => Self::FromList,
            (None, PullRequestState::Merged, _) => Self::Final,
            (None, PullRequestState::Open | PullRequestState::Closed, true) => Self::NotFound,
            (None, PullRequestState::Open | PullRequestState::Closed, false) => Self::Read,
        }
    }

    /// The pinned pull requests a refresh that ended with `outcome` reads
    /// again, in pin order: nothing after a failed refresh, while GitHub
    /// asks to wait or without a client; else those [`Self::of`] says to
    /// read (none GitHub did not find this session, `not_found`). The pin
    /// cap bounds them to 20 core requests and one GraphQL request per
    /// repository among them.
    pub fn targets(
        access: GitHubAccess,
        outcome: RefreshOutcome,
        fetched: &QueueLists,
        not_found: &HashSet<u64>,
    ) -> Vec<PullRequest> {
        match (access, outcome) {
            (GitHubAccess::Throttled | GitHubAccess::CachedOnly, _)
            | (GitHubAccess::Client, RefreshOutcome::Failed) => Vec::new(),
            (GitHubAccess::Client, RefreshOutcome::Succeeded) => fetched
                .pinned
                .iter()
                .filter(|pinned| Self::of(pinned, fetched, not_found) == Self::Read)
                .cloned()
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{RepoRef, User};

    use super::*;

    fn pull_request(id: u64, state: PullRequestState) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: String::new(),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state,
            created_at: String::new(),
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// Pins: #1 listed (reviewed), #2 merged, #3 open, #4 closed, #5 Others.
    fn fetched() -> QueueLists {
        QueueLists {
            reviewed: vec![pull_request(1, PullRequestState::Open)],
            others: vec![pull_request(5, PullRequestState::Open)],
            pinned: vec![
                pull_request(1, PullRequestState::Open),
                pull_request(2, PullRequestState::Merged),
                pull_request(3, PullRequestState::Open),
                pull_request(4, PullRequestState::Closed),
                pull_request(5, PullRequestState::Open),
            ],
            ..QueueLists::default()
        }
    }

    /// A listed pin takes the list's copy and a merged one is final; the
    /// open and closed ones in no list are read, in pin order.
    #[test]
    fn reads_only_unlisted_unmerged_pins() {
        let fetched = fetched();
        let decisions: Vec<PinnedReread> = fetched
            .pinned
            .iter()
            .map(|pinned| PinnedReread::of(pinned, &fetched, &HashSet::new()))
            .collect();
        assert_eq!(
            decisions,
            [
                PinnedReread::FromList,
                PinnedReread::Final,
                PinnedReread::Read,
                PinnedReread::Read,
                PinnedReread::FromList,
            ]
        );
        let ids: Vec<u64> = PinnedReread::targets(
            GitHubAccess::Client,
            RefreshOutcome::Succeeded,
            &fetched,
            &HashSet::new(),
        )
        .iter()
        .map(|target| target.id)
        .collect();
        assert_eq!(ids, [3, 4]);
    }

    /// Nothing is read while GitHub asks to wait, without a client, or
    /// after a failed refresh.
    #[test]
    fn reads_nothing_throttled_offline_or_after_a_failure() {
        let fetched = fetched();
        for (access, outcome) in [
            (GitHubAccess::Throttled, RefreshOutcome::Succeeded),
            (GitHubAccess::CachedOnly, RefreshOutcome::Succeeded),
            (GitHubAccess::Client, RefreshOutcome::Failed),
        ] {
            assert_eq!(
                PinnedReread::targets(access, outcome, &fetched, &HashSet::new()),
                Vec::<PullRequest>::new()
            );
        }
    }

    /// A pin GitHub did not find this session is not read again, unless a
    /// list holds it (its copy is free) or it is merged anyway; the others
    /// still are.
    #[test]
    fn a_pin_not_found_is_not_read_again() {
        let fetched = fetched();
        let not_found: HashSet<u64> = [1, 2, 3].into();
        let decisions: Vec<PinnedReread> = fetched
            .pinned
            .iter()
            .map(|pinned| PinnedReread::of(pinned, &fetched, &not_found))
            .collect();
        assert_eq!(
            decisions,
            [
                PinnedReread::FromList,
                PinnedReread::Final,
                PinnedReread::NotFound,
                PinnedReread::Read,
                PinnedReread::FromList,
            ]
        );
        let ids: Vec<u64> = PinnedReread::targets(
            GitHubAccess::Client,
            RefreshOutcome::Succeeded,
            &fetched,
            &not_found,
        )
        .iter()
        .map(|target| target.id)
        .collect();
        assert_eq!(ids, [4]);
    }
}
