use std::collections::HashMap;

use qd_github::PullRequest;

use super::queue_lists::QueueLists;
use crate::listed_copy::listed_copy;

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
            diff_stats: None,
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
}
