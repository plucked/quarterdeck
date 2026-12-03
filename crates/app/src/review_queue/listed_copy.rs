use std::collections::HashMap;

use qd_github::{ListingDecision, PullRequest, ReportedState};

use super::queue_lists::QueueLists;

/// The copy of `known` to keep when a list brings `listed` (the same pull
/// request): the list's, except that it never undoes a merge or, unless
/// newer, a close known already ([`ReportedState::after_listing`]): GitHub's
/// search index can still list a pull request just merged or closed here
/// as open. A kept state keeps its `updated_at` (for one finished here, the
/// finish time), so a later lagging copy is still not newer.
pub fn listed_copy(known: &PullRequest, listed: &PullRequest) -> PullRequest {
    let mut copy = listed.clone();
    match ReportedState::after_listing(ReportedState::of(known), ReportedState::of(listed)) {
        ListingDecision::TakeListed => {}
        ListingDecision::KeepKnown => {
            copy.state = known.state;
            copy.updated_at.clone_from(&known.updated_at);
        }
    }
    copy
}

/// What `known` becomes when a direct read of the same pull request (its
/// issue) brings `read`, or `None` when that changes nothing: the rule of
/// [`listed_copy`], since such a read can be asked before a merge or close
/// done here and answer after it, as stale as a lagging list. A newer
/// reopen on GitHub is taken. The pinned and opened copies and the
/// selection all take a read through this.
pub fn copy_after_read(known: &PullRequest, read: &PullRequest) -> Option<PullRequest> {
    let copy = listed_copy(known, read);
    (copy != *known).then_some(copy)
}

/// `lists` (just fetched) with each pull request also known from `known`
/// (the lists before, the opened and pinned ones included) as [`listed_copy`] keeps
/// it: a pull request merged or closed here shows so in its row too while
/// GitHub's search still lists it open. No request.
pub fn keep_known_states(lists: &mut QueueLists, known: &QueueLists) {
    let known_by_id: HashMap<u64, &PullRequest> = known
        .iter()
        .chain(&known.opened)
        .chain(&known.pinned)
        .map(|pull_request| (pull_request.id, pull_request))
        .collect();
    let regular_lists = [
        &mut lists.authored,
        &mut lists.review_requested,
        &mut lists.reviewed,
        &mut lists.others,
    ];
    for pull_request in regular_lists.into_iter().flatten() {
        if let Some(known) = known_by_id.get(&pull_request.id) {
            *pull_request = listed_copy(known, pull_request);
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;

    fn pull_request(id: u64, state: PullRequestState, updated_at: &str) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: format!("Gadget {updated_at}"),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state,
            created_at: String::new(),
            updated_at: updated_at.into(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
        }
    }

    /// Lists that still hold a pull request merged here open (a lagging
    /// search) show it merged, with the finish stamp and the newer title;
    /// a closed one listed newer is open again; unknown ones stay as listed.
    #[test]
    fn rows_keep_a_merge_or_close_known_here() {
        let known = QueueLists {
            authored: vec![pull_request(1, PullRequestState::Merged, "t5")],
            opened: vec![pull_request(2, PullRequestState::Closed, "t5")],
            ..QueueLists::default()
        };
        let mut lists = QueueLists {
            authored: vec![
                pull_request(1, PullRequestState::Open, "t6"),
                pull_request(3, PullRequestState::Open, "t1"),
            ],
            reviewed: vec![pull_request(2, PullRequestState::Open, "t9")],
            ..QueueLists::default()
        };
        keep_known_states(&mut lists, &known);
        let merged = &lists.authored[0];
        assert_eq!(
            (
                merged.state,
                merged.updated_at.as_str(),
                merged.title.as_str()
            ),
            (PullRequestState::Merged, "t5", "Gadget t6")
        );
        assert_eq!(lists.authored[1].state, PullRequestState::Open);
        assert_eq!(lists.reviewed[0].state, PullRequestState::Open);
    }

    /// A read answering after a merge here keeps the merge (and its stamp)
    /// but takes the newer title; one after a close keeps it unless newer
    /// (a reopen); a read that changes nothing gives nothing.
    #[test]
    fn a_read_never_undoes_a_finish_known_here() {
        let merged = pull_request(1, PullRequestState::Merged, "t5");
        let mut lagging = pull_request(1, PullRequestState::Open, "t4");
        lagging.title = "Renamed".into();
        let copy = copy_after_read(&merged, &lagging).unwrap();
        assert_eq!(
            (copy.state, copy.updated_at.as_str(), copy.title.as_str()),
            (PullRequestState::Merged, "t5", "Renamed")
        );

        let closed = pull_request(2, PullRequestState::Closed, "t5");
        let mut stale = pull_request(2, PullRequestState::Open, "t4");
        stale.title.clone_from(&closed.title);
        assert_eq!(copy_after_read(&closed, &stale), None);
        let reopened = pull_request(2, PullRequestState::Open, "t6");
        assert_eq!(copy_after_read(&closed, &reopened), Some(reopened));
        assert_eq!(copy_after_read(&closed, &closed), None);
    }
}
