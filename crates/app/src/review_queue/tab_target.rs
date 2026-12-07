use std::collections::HashSet;

use qd_cache::QueueTab;
use qd_github::{PullRequest, RepoRef};

use super::queue_query::QueueQuery;
use super::shown_pull_requests::ShownPullRequests;

/// A pull request the query names exactly that another tab shows: a
/// "Show owner/name#12 in To review" row above the results, which switches
/// to that tab and selects it (what Return does when neither the shown tab
/// nor the Opened group has the named pull request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabTarget {
    pub tab: QueueTab,
    pub pull_request_id: u64,
    pub repo: RepoRef,
    pub number: u64,
}

impl TabTarget {
    /// `Show owner/name#12 in To review`, as its row says.
    pub fn label(&self) -> String {
        format!(
            "Show {}#{} in {}",
            self.repo.full_name(),
            self.number,
            tab_name(self.tab)
        )
    }

    /// The rows a query naming a pull request offers: each pull request it
    /// names exactly ([`QueueQuery::is_referenced`]: that number, in its
    /// repository when named) that another tab shows (Mine, To review,
    /// Others, Pinned in that order; each pull request once), unless the
    /// shown tab or the Opened group has it already. A pin not read yet
    /// (a placeholder) is never a target. None for words.
    pub fn for_query(
        query: &QueueQuery,
        shown: &ShownPullRequests<'_>,
        current: QueueTab,
    ) -> Vec<Self> {
        if query.reference().is_none() {
            return Vec::new();
        }
        let is_named = |pull_request: &&PullRequest| query.is_referenced(pull_request);

        // Those the shown tab or the Opened group has need no row.
        let mut placed: HashSet<u64> = shown
            .selectable_in(current)
            .chain(&shown.lists.opened)
            .filter(is_named)
            .map(|pull_request| pull_request.id)
            .collect();

        // The others, by the first other tab showing each.
        let mut targets = Vec::new();
        for tab in QueueTab::ALL.into_iter().filter(|tab| *tab != current) {
            for pull_request in shown.selectable_in(tab).filter(is_named) {
                if placed.insert(pull_request.id) {
                    targets.push(Self {
                        tab,
                        pull_request_id: pull_request.id,
                        repo: pull_request.repo.clone(),
                        number: pull_request.number,
                    });
                }
            }
        }
        targets
    }
}

/// A tab's name as its label says it.
fn tab_name(tab: QueueTab) -> &'static str {
    match tab {
        QueueTab::Authored => "Mine",
        QueueTab::ReviewRequested => "To review",
        QueueTab::Others => "Others",
        QueueTab::Pinned => "Pinned",
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, User};

    use super::*;
    use crate::review_queue::queue_lists::QueueLists;

    fn pull_request(name: &str, number: u64) -> PullRequest {
        PullRequest {
            id: number * 100 + u64::try_from(name.len()).unwrap(),
            number,
            repo: RepoRef {
                owner: "octo".into(),
                name: name.into(),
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

    fn labels(query: &str, lists: &QueueLists, current: QueueTab) -> Vec<String> {
        let shown = ShownPullRequests {
            lists,
            others_shown: &lists.others,
        };
        TabTarget::for_query(&QueueQuery::parse(query), &shown, current)
            .iter()
            .map(TabTarget::label)
            .collect()
    }

    /// `#12` in Mine, with `a#12` in To review and `b#120` in Mine: To
    /// review's `#12` is offered; `#120` is no exact match.
    #[test]
    fn offers_the_exact_one_in_another_tab() {
        let lists = QueueLists {
            authored: vec![pull_request("b", 120)],
            review_requested: vec![pull_request("a", 12)],
            ..QueueLists::default()
        };
        assert_eq!(
            labels("#12", &lists, QueueTab::Authored),
            ["Show octo/a#12 in To review"]
        );
        assert_eq!(
            labels("octo/a#12", &lists, QueueTab::Authored),
            ["Show octo/a#12 in To review"]
        );
        assert_eq!(
            labels("octo/b#12", &lists, QueueTab::Authored),
            Vec::<String>::new()
        );
    }

    /// A pull request only the Pinned tab shows is offered there; from the
    /// Pinned tab, one Mine also shows is offered in Mine.
    #[test]
    fn offers_the_pinned_tab() {
        let lists = QueueLists {
            authored: vec![pull_request("a", 12)],
            pinned: vec![pull_request("a", 12), pull_request("bb", 7)],
            ..QueueLists::default()
        };
        assert_eq!(
            labels("octo/bb#7", &lists, QueueTab::Authored),
            ["Show octo/bb#7 in Pinned"]
        );
        assert_eq!(
            labels("octo/a#12", &lists, QueueTab::Pinned),
            Vec::<String>::new()
        );
        assert_eq!(
            labels("octo/a#12", &lists, QueueTab::Others),
            ["Show octo/a#12 in Mine"]
        );
    }

    /// Nothing for the shown tab's own or an opened one, nor for words;
    /// each pull request once, by the first other tab showing it.
    #[test]
    fn skips_what_shows_here_and_repeats() {
        // Each name a different length, so each pull request a different id.
        let lists = QueueLists {
            authored: vec![pull_request("a", 12), pull_request("ccc", 12)],
            review_requested: vec![pull_request("ccc", 12), pull_request("bb", 12)],
            others: vec![pull_request("dddd", 12)],
            opened: vec![pull_request("dddd", 12)],
            ..QueueLists::default()
        };
        assert_eq!(
            labels("12", &lists, QueueTab::Others),
            [
                "Show octo/a#12 in Mine",
                "Show octo/ccc#12 in Mine",
                "Show octo/bb#12 in To review"
            ]
        );
        assert_eq!(
            labels("12", &lists, QueueTab::Authored),
            ["Show octo/bb#12 in To review"]
        );
        assert_eq!(
            labels("gadget 12", &lists, QueueTab::Authored),
            Vec::<String>::new()
        );
    }

    /// A pin not read yet is offered in no tab: its reference is left to
    /// the "Open …" row, which reads it.
    #[test]
    fn never_offers_a_placeholder_pin() {
        let mut lists = QueueLists {
            authored: vec![pull_request("a", 12)],
            pinned: vec![pull_request("bb", 7)],
            ..QueueLists::default()
        };
        lists.pin_placeholders.insert(pull_request("bb", 7).id);
        assert_eq!(
            labels("octo/bb#7", &lists, QueueTab::Authored),
            Vec::<String>::new()
        );
        assert_eq!(labels("7", &lists, QueueTab::Others), Vec::<String>::new());
    }
}
