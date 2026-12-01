use qd_github::PullRequestState;

use super::queue_lists::QueueLists;

/// Recording a merge or close done here on the lists' copies.
impl QueueLists {
    /// Gives every copy of pull request `id` (in any list, the opened one
    /// included) `state` and `finished_at` as its `updated_at`, so a later
    /// lagging list copy is not newer; whether the opened list changed (it
    /// is saved).
    pub fn mark_finished(&mut self, id: u64, state: PullRequestState, finished_at: &str) -> bool {
        let mut is_opened_changed = false;
        let lists = [
            &mut self.authored,
            &mut self.review_requested,
            &mut self.reviewed,
            &mut self.others,
        ];
        for pull_request in lists.into_iter().flatten() {
            if pull_request.id == id {
                pull_request.state = state;
                finished_at.clone_into(&mut pull_request.updated_at);
            }
        }
        for opened in &mut self.opened {
            if opened.id == id {
                opened.state = state;
                finished_at.clone_into(&mut opened.updated_at);
                is_opened_changed = true;
            }
        }
        is_opened_changed
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequest, RepoRef, User};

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
        }
    }

    /// Every copy of the pull request takes the state and the stamp; others stay.
    #[test]
    fn marks_every_copy() {
        let mut lists = QueueLists {
            authored: vec![pull_request(1), pull_request(2)],
            reviewed: vec![pull_request(1)],
            ..QueueLists::default()
        };
        assert!(!lists.mark_finished(1, PullRequestState::Merged, "t9"));
        for copy in [&lists.authored[0], &lists.reviewed[0]] {
            assert_eq!(
                (copy.state, copy.updated_at.as_str()),
                (PullRequestState::Merged, "t9")
            );
        }
        assert_eq!(lists.authored[1].state, PullRequestState::Open);
        lists.opened.push(pull_request(3));
        assert!(lists.mark_finished(3, PullRequestState::Closed, "t9"));
        assert_eq!(lists.opened[0].state, PullRequestState::Closed);
    }
}
