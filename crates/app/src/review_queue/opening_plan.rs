use qd_github::PullRequest;

use super::open_target::OpenTarget;
use super::resolved_target::ResolvedTarget;
use super::shown_pull_requests::ShownPullRequests;

/// What opening a pull request does, by the rule of [`ShownPullRequests`]:
/// one with a row is selected there; one without a row goes to the
/// Opened group (and is selected there); only one the queue does not hold
/// at all costs requests.
#[derive(Debug, PartialEq, Eq)]
pub enum OpeningPlan {
    /// A tab shows it: select it (as listed).
    SelectShown(PullRequest),
    /// The Opened group has it: select it there, by id.
    SelectOpened(u64),
    /// A list holds it without a row (`reviewed`, an Others pull request
    /// its filter hides), or GitHub just sent it: put it first in the
    /// Opened group and select it there.
    Add(PullRequest),
    /// The queue does not hold it: ask GitHub.
    Fetch,
}

impl OpeningPlan {
    /// Decides for an "Open …" row's `target`, given what the tabs show
    /// and the targets opened this session (`resolved`: a renamed
    /// repository's pull request is known by its id).
    pub fn decide(
        target: &OpenTarget,
        shown: &ShownPullRequests<'_>,
        resolved: &[ResolvedTarget],
    ) -> Self {
        let lists = shown.lists;
        let resolved_id = ResolvedTarget::id_of(resolved, target);
        let is_target = |pull_request: &PullRequest| {
            Some(pull_request.id) == resolved_id
                || (pull_request.number == target.number
                    && pull_request.repo.is_same_as(&target.repo))
        };
        let with_row = shown
            .find(&target.repo, target.number)
            .or_else(|| resolved_id.and_then(|id| shown.find_by_id(id)));
        let opened = lists.opened.iter().find(|opened| is_target(opened));
        let listed = lists.iter().find(|listed| is_target(listed));
        match (with_row, opened, listed) {
            (Some(with_row), _, _) => Self::SelectShown(with_row.clone()),
            (None, Some(opened), _) => Self::SelectOpened(opened.id),
            (None, None, Some(listed)) => Self::Add(listed.clone()),
            (None, None, None) => Self::Fetch,
        }
    }

    /// Decides for `fetched`, what GitHub answered for an opened target:
    /// selected where a tab shows it (it may have arrived meanwhile), else
    /// put in the Opened group.
    pub fn after_fetch(fetched: PullRequest, shown: &ShownPullRequests<'_>) -> Self {
        match shown.find_by_id(fetched.id) {
            Some(with_row) => Self::SelectShown(with_row.clone()),
            None => Self::Add(fetched),
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;
    use crate::review_queue::queue_lists::QueueLists;

    fn repo(name: &str) -> RepoRef {
        RepoRef {
            owner: "octo".into(),
            name: name.into(),
        }
    }

    fn pull_request(name: &str, number: u64) -> PullRequest {
        PullRequest {
            id: number,
            number,
            repo: repo(name),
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
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
        }
    }

    fn target(name: &str, number: u64) -> OpenTarget {
        OpenTarget {
            repo: repo(name),
            number,
        }
    }

    /// Mine shows widgets#1; `reviewed` holds gears#2; Others holds tools#3
    /// (shown) and tools#4 (its filter hides it); gizmos#5 was opened.
    fn lists() -> QueueLists {
        QueueLists {
            authored: vec![pull_request("widgets", 1)],
            reviewed: vec![pull_request("gears", 2)],
            others: vec![pull_request("tools", 3), pull_request("tools", 4)],
            opened: vec![pull_request("gizmos", 5)],
            ..QueueLists::default()
        }
    }

    fn decide(target: &OpenTarget, resolved: &[ResolvedTarget]) -> OpeningPlan {
        let lists = lists();
        let others_shown = [lists.others[0].clone()];
        let shown = ShownPullRequests {
            lists: &lists,
            others_shown: &others_shown,
        };
        OpeningPlan::decide(target, &shown, resolved)
    }

    /// A pull request a tab shows is selected there, the repository's case aside.
    #[test]
    fn shown_one_is_selected() {
        let other_case = OpenTarget {
            repo: RepoRef {
                owner: "Octo".into(),
                name: "Widgets".into(),
            },
            number: 1,
        };
        assert_eq!(
            decide(&other_case, &[]),
            OpeningPlan::SelectShown(pull_request("widgets", 1))
        );
        assert_eq!(
            decide(&target("tools", 3), &[]),
            OpeningPlan::SelectShown(pull_request("tools", 3))
        );
    }

    /// One already reviewed (in `reviewed`, no tab shows it) or one its
    /// Others filter hides goes to the Opened group from the list's copy,
    /// without a request.
    #[test]
    fn listed_without_a_row_goes_to_opened() {
        assert_eq!(
            decide(&target("gears", 2), &[]),
            OpeningPlan::Add(pull_request("gears", 2))
        );
        assert_eq!(
            decide(&target("tools", 4), &[]),
            OpeningPlan::Add(pull_request("tools", 4))
        );
    }

    /// An opened one is selected in the Opened group; a renamed one too,
    /// by the id its old name was opened as; anything else is fetched.
    #[test]
    fn opened_selected_and_unknown_fetched() {
        assert_eq!(
            decide(&target("gizmos", 5), &[]),
            OpeningPlan::SelectOpened(5)
        );
        let renamed = [ResolvedTarget {
            target: target("old-gizmos", 5),
            pull_request_id: 5,
        }];
        assert_eq!(
            decide(&target("old-gizmos", 5), &renamed),
            OpeningPlan::SelectOpened(5)
        );
        assert_eq!(decide(&target("old-gizmos", 5), &[]), OpeningPlan::Fetch);
        assert_eq!(decide(&target("widgets", 9), &[]), OpeningPlan::Fetch);
    }

    /// A fetched pull request a tab shows meanwhile is selected there;
    /// otherwise it goes to the Opened group.
    #[test]
    fn fetched_goes_where_it_shows() {
        let lists = lists();
        let shown = ShownPullRequests {
            lists: &lists,
            others_shown: &[],
        };
        assert_eq!(
            OpeningPlan::after_fetch(pull_request("widgets", 1), &shown),
            OpeningPlan::SelectShown(pull_request("widgets", 1))
        );
        assert_eq!(
            OpeningPlan::after_fetch(pull_request("gears", 2), &shown),
            OpeningPlan::Add(pull_request("gears", 2))
        );
    }
}
