use qd_cache::QueueTab;
use qd_github::{PullRequest, RepoRef};

use super::queue_lists::QueueLists;

/// The tabs' rows: the one rule for whether a pull request "has a row".
/// It has one when a tab shows it without a search: Mine (`authored`), To
/// review (the review tab's list) or Others as its filters pass it, all
/// after the hidden branch rules (`lists` are the shown lists), or Pinned
/// (every pin, which neither rules nor filters narrow). `reviewed` is shown
/// by no tab, and an Others pull request its filter hides has no row
/// either, unless pinned. The search's "Open …" rows, the "Show … in" rows,
/// the Opened group, selecting a row and opening by number all go by this
/// rule.
///
/// It is also the one place that keeps a pin not read yet (a placeholder:
/// its cached row went with Clear cache) from being taken for its pull
/// request: the Pinned tab draws its row ([`Self::tab_list`]), but it is
/// never selected, never offered in another tab, and never found, so
/// opening its reference fetches the pull request and fills the pin in.
pub struct ShownPullRequests<'lists> {
    pub lists: &'lists QueueLists,
    /// The Others pull requests its filters pass.
    pub others_shown: &'lists [PullRequest],
}

impl<'lists> ShownPullRequests<'lists> {
    /// What `tab` shows (before a search narrows it): its rows, a pin not
    /// read yet included.
    pub fn tab_list(&self, tab: QueueTab) -> &'lists [PullRequest] {
        match tab {
            QueueTab::Authored => &self.lists.authored,
            QueueTab::ReviewRequested => self.lists.review_tab(),
            QueueTab::Others => self.others_shown,
            QueueTab::Pinned => &self.lists.pinned,
        }
    }

    /// The pull request `tab`'s row at `index` (of [`Self::tab_list`])
    /// stands for, when it can be selected: not a pin's placeholder.
    pub fn selectable_at(&self, tab: QueueTab, index: usize) -> Option<&'lists PullRequest> {
        self.tab_list(tab)
            .get(index)
            .filter(|pull_request| is_selectable(self.lists, pull_request))
    }

    /// The pull requests `tab` shows that can be selected, in its order.
    pub fn selectable_in(&self, tab: QueueTab) -> impl Iterator<Item = &'lists PullRequest> {
        let lists = self.lists;
        self.tab_list(tab)
            .iter()
            .filter(move |pull_request| is_selectable(lists, pull_request))
    }

    /// Every pull request a tab shows that can be selected, tab by tab.
    fn with_rows(&self) -> impl Iterator<Item = &'lists PullRequest> {
        QueueTab::ALL
            .into_iter()
            .flat_map(|tab| self.selectable_in(tab))
    }

    /// The pull request `number` of `repo` a tab shows (the repository's
    /// case aside), not a placeholder.
    pub fn find(&self, repo: &RepoRef, number: u64) -> Option<&'lists PullRequest> {
        self.with_rows().find(|pull_request| {
            pull_request.number == number && pull_request.repo.is_same_as(repo)
        })
    }

    /// The pull request with id `id` a tab shows, not a placeholder.
    pub fn find_by_id(&self, id: u64) -> Option<&'lists PullRequest> {
        self.with_rows().find(|pull_request| pull_request.id == id)
    }

    /// Whether a tab shows the pull request with id `id` as itself (a
    /// placeholder does not).
    pub fn has_row(&self, id: u64) -> bool {
        self.find_by_id(id).is_some()
    }
}

/// Whether `pull_request`, shown by a tab of `lists`, stands for itself:
/// every one does except a pin's placeholder (a pin not read yet).
fn is_selectable(lists: &QueueLists, pull_request: &PullRequest) -> bool {
    !lists.is_pin_placeholder(pull_request.id)
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, User};

    use super::*;

    fn pull_request(number: u64) -> PullRequest {
        PullRequest {
            id: number,
            number,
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
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// Mine, To review, the Others pull requests its filters pass and the
    /// pinned ones have rows; `reviewed`, a filtered-out Others one and an
    /// opened one do not, unless pinned.
    #[test]
    fn only_what_a_tab_shows_has_a_row() {
        let lists = QueueLists {
            authored: vec![pull_request(1)],
            review_requested: vec![pull_request(2)],
            reviewed: vec![pull_request(3), pull_request(7)],
            others: vec![pull_request(4), pull_request(5)],
            opened: vec![pull_request(6)],
            pinned: vec![pull_request(7)],
            ..QueueLists::default()
        };
        let others_shown = [pull_request(4)];
        let shown = ShownPullRequests {
            lists: &lists,
            others_shown: &others_shown,
        };
        let with_rows: Vec<u64> = (1..=7).filter(|id| shown.has_row(*id)).collect();
        assert_eq!(with_rows, [1, 2, 4, 7]);
        assert_eq!(shown.tab_list(QueueTab::Pinned), [pull_request(7)]);
        let other_case = RepoRef {
            owner: "Octo".into(),
            name: "Widgets".into(),
        };
        assert_eq!(shown.find(&other_case, 2).map(|found| found.id), Some(2));
        assert_eq!(shown.find(&other_case, 3), None);
    }

    /// A pin not read yet draws its row in Pinned but is never selected,
    /// found or counted as shown; once read it is.
    #[test]
    fn a_placeholder_pin_is_a_row_but_never_a_selection() {
        let mut lists = QueueLists {
            pinned: vec![pull_request(5), pull_request(7)],
            ..QueueLists::default()
        };
        lists.pin_placeholders.insert(5);
        let shown = ShownPullRequests {
            lists: &lists,
            others_shown: &[],
        };
        assert_eq!(shown.tab_list(QueueTab::Pinned).len(), 2);
        assert_eq!(shown.selectable_at(QueueTab::Pinned, 0), None);
        assert_eq!(
            shown
                .selectable_at(QueueTab::Pinned, 1)
                .map(|found| found.id),
            Some(7)
        );
        let selectable: Vec<u64> = shown
            .selectable_in(QueueTab::Pinned)
            .map(|pinned| pinned.id)
            .collect();
        assert_eq!(selectable, [7]);
        assert!(!shown.has_row(5));
        assert_eq!(shown.find(&pull_request(5).repo, 5), None);
        assert!(shown.has_row(7));
    }
}
