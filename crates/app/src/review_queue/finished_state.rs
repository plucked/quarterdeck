use qd_github::{PullRequest, PullRequestState};

use super::finished_copies::FinishedCopies;
use super::queue_lists::QueueLists;

/// Recording a merge or close done here on the lists' copies.
impl QueueLists {
    /// Gives every copy of pull request `id` (in any list, the opened and
    /// pinned ones included) `state` and `finished_at` as its `updated_at`,
    /// so a later lagging list copy is not newer; which of the opened and
    /// pinned lists changed (they are saved).
    pub fn mark_finished(
        &mut self,
        id: u64,
        state: PullRequestState,
        finished_at: &str,
    ) -> FinishedCopies {
        let regular_lists = [
            &mut self.authored,
            &mut self.review_requested,
            &mut self.reviewed,
            &mut self.others,
        ];
        for list in regular_lists {
            mark_copies(list, id, state, finished_at);
        }
        FinishedCopies {
            is_opened_changed: mark_copies(&mut self.opened, id, state, finished_at),
            is_pinned_changed: mark_copies(&mut self.pinned, id, state, finished_at),
        }
    }
}

/// Gives the copies of pull request `id` in `list` `state` and
/// `finished_at`; whether `list` held one.
fn mark_copies(
    list: &mut [PullRequest],
    id: u64,
    state: PullRequestState,
    finished_at: &str,
) -> bool {
    let mut is_changed = false;
    for pull_request in list.iter_mut().filter(|pull_request| pull_request.id == id) {
        pull_request.state = state;
        finished_at.clone_into(&mut pull_request.updated_at);
        is_changed = true;
    }
    is_changed
}

#[cfg(test)]
mod tests {
    use qd_github::{RepoRef, User};

    use super::*;

    fn pull_request(id: u64) -> PullRequest {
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
            state: PullRequestState::Open,
            created_at: String::new(),
            updated_at: "t1".into(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// Every copy of the pull request takes the state and the stamp (the
    /// opened and pinned ones too, which are then saved); others stay.
    #[test]
    fn marks_every_copy() {
        let mut lists = QueueLists {
            authored: vec![pull_request(1), pull_request(2)],
            reviewed: vec![pull_request(1)],
            ..QueueLists::default()
        };
        assert_eq!(
            lists.mark_finished(1, PullRequestState::Merged, "t9"),
            FinishedCopies {
                is_opened_changed: false,
                is_pinned_changed: false,
            }
        );
        for copy in [&lists.authored[0], &lists.reviewed[0]] {
            assert_eq!(
                (copy.state, copy.updated_at.as_str()),
                (PullRequestState::Merged, "t9")
            );
        }
        assert_eq!(lists.authored[1].state, PullRequestState::Open);
        lists.opened.push(pull_request(3));
        assert!(
            lists
                .mark_finished(3, PullRequestState::Closed, "t9")
                .is_opened_changed
        );
        assert_eq!(lists.opened[0].state, PullRequestState::Closed);
        lists.pinned.push(pull_request(4));
        assert_eq!(
            lists.mark_finished(4, PullRequestState::Merged, "t9"),
            FinishedCopies {
                is_opened_changed: false,
                is_pinned_changed: true,
            }
        );
        assert_eq!(lists.pinned[0].state, PullRequestState::Merged);
    }
}
