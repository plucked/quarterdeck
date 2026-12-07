use qd_github::PullRequest;

use super::queue_lists::QueueLists;
use super::shown_pull_requests::ShownPullRequests;
use crate::listed_copy::listed_copy;

/// How many opened pull requests the queue keeps; the oldest opened drops out.
const MAX_OPENED: usize = 20;

/// The rules of the Opened list: pull requests opened by number or link
/// (merged and closed ones too), newest first, each once, at most
/// [`MAX_OPENED`], and only while no tab shows them (the rule of
/// [`ShownPullRequests`]: `reviewed` and filtered-out Others ones have no
/// row, so they stay).
impl QueueLists {
    /// Puts `pull_request` first among the opened ones (moving it there
    /// when it was opened before); the oldest drops out past the cap.
    pub fn add_opened(&mut self, pull_request: PullRequest) {
        self.opened.retain(|opened| opened.id != pull_request.id);
        self.opened.insert(0, pull_request);
        self.opened.truncate(MAX_OPENED);
    }

    /// Replaces the opened pull request with `pull_request`'s id in place
    /// (a newer version of it); whether it was there.
    pub fn update_opened(&mut self, pull_request: PullRequest) -> bool {
        match self
            .opened
            .iter_mut()
            .find(|opened| opened.id == pull_request.id)
        {
            Some(opened) => {
                *opened = pull_request;
                true
            }
            None => false,
        }
    }

    /// Takes the opened pull request with id `id` out; whether it was there.
    pub fn remove_opened(&mut self, id: u64) -> bool {
        let before = self.opened.len();
        self.opened.retain(|opened| opened.id != id);
        self.opened.len() != before
    }

    /// The opened list as a refresh leaves it: without those a tab shows
    /// now (`others_shown`: what the Others filters pass), and each one a
    /// regular list holds without a row (`reviewed`, a filtered-out Others
    /// one) in the list's newer version, a known merge or close kept
    /// (`listed_copy`); order kept.
    pub fn reconciled_opened(&self, others_shown: &[PullRequest]) -> Vec<PullRequest> {
        let shown = ShownPullRequests {
            lists: self,
            others_shown,
        };
        self.opened
            .iter()
            .filter(|opened| !shown.has_row(opened.id))
            .map(|opened| {
                self.find_by_id(opened.id)
                    .map_or_else(|| opened.clone(), |listed| listed_copy(opened, listed))
            })
            .collect()
    }

    /// The opened pull request with id `id`.
    pub fn find_opened(&self, id: u64) -> Option<&PullRequest> {
        self.opened.iter().find(|opened| opened.id == id)
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;

    fn pull_request(id: u64) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: format!("Gadget {id}"),
            body: None,
            author: User {
                login: "ana".into(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: PullRequestState::Merged,
            created_at: String::new(),
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    fn opened_ids(lists: &QueueLists) -> Vec<u64> {
        lists.opened.iter().map(|opened| opened.id).collect()
    }

    /// The newest opened comes first; opening one again moves it to the top.
    #[test]
    fn newest_first_each_once() {
        let mut lists = QueueLists::default();
        for id in [1, 2, 3] {
            lists.add_opened(pull_request(id));
        }
        assert_eq!(opened_ids(&lists), [3, 2, 1]);
        lists.add_opened(pull_request(1));
        assert_eq!(opened_ids(&lists), [1, 3, 2]);
    }

    /// Past twenty, the oldest opened drops out.
    #[test]
    fn keeps_at_most_twenty() {
        let mut lists = QueueLists::default();
        for id in 1..=21 {
            lists.add_opened(pull_request(id));
        }
        assert_eq!(lists.opened.len(), MAX_OPENED);
        assert_eq!(lists.opened[0].id, 21);
        assert!(lists.find_opened(1).is_none());
        assert!(lists.find_opened(2).is_some());
    }

    /// One a tab shows after a refresh leaves the Opened list; one only
    /// `reviewed` holds, or Others with its filter hiding it, stays (in
    /// the list's newer version), so it keeps a row.
    #[test]
    fn leaves_only_when_a_tab_shows_it() {
        let mut lists = QueueLists::default();
        for id in [1, 2, 3, 4] {
            lists.add_opened(pull_request(id));
        }
        assert_eq!(lists.reconciled_opened(&[]), lists.opened);

        // Mine shows 1, Others shows 2; `reviewed` has 3, Others hides 4.
        let mut reviewed = pull_request(3);
        reviewed.state = PullRequestState::Open;
        lists.authored.push(pull_request(1));
        lists.others.extend([pull_request(2), pull_request(4)]);
        lists.reviewed.push(reviewed);
        let others_shown = [pull_request(2)];
        let reconciled = lists.reconciled_opened(&others_shown);
        assert_eq!(
            reconciled
                .iter()
                .map(|opened| opened.id)
                .collect::<Vec<_>>(),
            [4, 3]
        );
    }

    /// A merged opened one that a lagging list still holds open stays merged.
    #[test]
    fn a_list_keeps_a_merged_opened_one_merged() {
        let mut lists = QueueLists::default();
        lists.add_opened(pull_request(1));
        let mut still_open = pull_request(1);
        still_open.state = PullRequestState::Open;
        still_open.title = "Newer title".into();
        lists.reviewed.push(still_open);
        let reconciled = lists.reconciled_opened(&[]);
        assert_eq!(reconciled[0].state, PullRequestState::Merged);
        assert_eq!(reconciled[0].title, "Newer title");
    }

    /// Removing takes exactly that one out; updating keeps its place.
    #[test]
    fn removes_and_updates_in_place() {
        let mut lists = QueueLists::default();
        for id in [1, 2, 3] {
            lists.add_opened(pull_request(id));
        }
        let mut newer = pull_request(2);
        newer.title = "Renamed".into();
        assert!(lists.update_opened(newer));
        assert_eq!(lists.opened[1].title, "Renamed");
        assert!(!lists.update_opened(pull_request(9)));
        assert!(lists.remove_opened(2));
        assert!(!lists.remove_opened(2));
        assert_eq!(opened_ids(&lists), [3, 1]);
    }
}
