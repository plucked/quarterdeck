use qd_github::PullRequest;

use super::selection_origin::SelectionOrigin;

/// What happens to the selection when the lists are replaced by a refresh.
#[derive(Debug, PartialEq, Eq)]
pub enum SelectionAfterRefresh<'lists> {
    /// Nothing was selected, or the listed pull request left every list.
    Cleared,
    /// The selection stays as it is (a stack layer in no list, a pull
    /// request just reviewed, merged or closed, one opened by number or
    /// one pinned).
    Unchanged,
    /// The same pull request with the latest metadata, including stack membership.
    Refreshed(&'lists PullRequest),
}

impl<'lists> SelectionAfterRefresh<'lists> {
    /// Decides the selection given whether something was selected before
    /// the refresh, where it came from, and the same id in the refreshed lists.
    pub fn decide(
        was_selected: bool,
        origin: SelectionOrigin,
        refreshed: Option<&'lists PullRequest>,
    ) -> Self {
        match (was_selected, refreshed, origin) {
            (false, _, _) | (true, None, SelectionOrigin::Listed) => Self::Cleared,
            (true, Some(refreshed), _) => Self::Refreshed(refreshed),
            (
                true,
                None,
                SelectionOrigin::StackLayer
                | SelectionOrigin::Finished
                | SelectionOrigin::Opened
                | SelectionOrigin::Pinned,
            ) => Self::Unchanged,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qd_github::{RepoRef, User};

    fn pull_request(id: u64, updated_at: &str) -> PullRequest {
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
            updated_at: updated_at.into(),
            branches: None,
            viewer_review: None,
            diff_stats: None,
            labels: Vec::new(),
            stack: None,
        }
    }

    /// Without a previous selection nothing is selected afterwards.
    #[test]
    fn no_previous_selection_clears() {
        assert_eq!(
            SelectionAfterRefresh::decide(false, SelectionOrigin::Listed, None),
            SelectionAfterRefresh::Cleared
        );
    }

    /// A listed pull request that left every list clears the selection.
    #[test]
    fn removed_listed_pull_request_clears() {
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Listed, None),
            SelectionAfterRefresh::Cleared
        );
    }

    /// A stack layer opened from the map stays selected though no list has it.
    #[test]
    fn unlisted_stack_layer_stays() {
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::StackLayer, None),
            SelectionAfterRefresh::Unchanged
        );
    }

    /// A pull request just reviewed, merged or closed stays selected after leaving the lists.
    #[test]
    fn finished_pull_request_stays() {
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Finished, None),
            SelectionAfterRefresh::Unchanged
        );
    }

    /// A pull request opened by number stays selected though no regular list has it.
    #[test]
    fn opened_pull_request_stays() {
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Opened, None),
            SelectionAfterRefresh::Unchanged
        );
    }

    /// A pinned pull request stays selected though no regular list has it.
    #[test]
    fn pinned_pull_request_stays() {
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Pinned, None),
            SelectionAfterRefresh::Unchanged
        );
    }

    /// An opened pull request that a list now has is taken as the list has it.
    #[test]
    fn opened_pull_request_now_listed_is_refreshed() {
        let refreshed = pull_request(1, "t2");
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Opened, Some(&refreshed)),
            SelectionAfterRefresh::Refreshed(&refreshed)
        );
    }

    /// A pull request still listed is taken as the refresh has it.
    #[test]
    fn listed_pull_request_is_refreshed() {
        let refreshed = pull_request(1, "t2");
        assert_eq!(
            SelectionAfterRefresh::decide(true, SelectionOrigin::Listed, Some(&refreshed)),
            SelectionAfterRefresh::Refreshed(&refreshed)
        );
    }
}
