use qd_cache::QueueTab;
use qd_github::{PullRequest, PullRequestReference, RepoRef};

use super::open_target::OpenTarget;
use super::queue_query::QueueQuery;
use super::resolved_target::ResolvedTarget;
use super::search_matches::SearchMatches;
use super::shown_pull_requests::ShownPullRequests;
use super::tab_target::TabTarget;

/// What the search looks through: what the tabs show (the lists after
/// the hidden branch rules, Others after its filters), the shown tab
/// (whose repositories come first among the "Open …" rows), the watched
/// repositories, and the targets opened this session.
pub struct SearchedLists<'lists> {
    pub shown: ShownPullRequests<'lists>,
    pub tab: QueueTab,
    pub watched: &'lists [RepoRef],
    pub resolved: &'lists [ResolvedTarget],
}

impl SearchedLists<'_> {
    /// Whether `target` needs no "Open …" row: a tab shows it, the Opened
    /// group has it, or it was opened this session as a pull request
    /// either shows (a renamed repository answers under its new name).
    fn is_found(&self, target: &OpenTarget) -> bool {
        let lists = self.shown.lists;
        let is_shown_id = |id: u64| self.shown.has_row(id) || lists.find_opened(id).is_some();
        self.shown.find(&target.repo, target.number).is_some()
            || lists.opened.iter().any(|opened| {
                opened.number == target.number && opened.repo.is_same_as(&target.repo)
            })
            || ResolvedTarget::id_of(self.resolved, target).is_some_and(is_shown_id)
    }

    /// The repositories a bare number may be in: the shown tab's, then the
    /// other lists', the opened and pinned ones' and the watched ones, each
    /// once (a name differing only in case is the same repository).
    fn known_repositories(&self) -> Vec<&RepoRef> {
        let lists = self.shown.lists;
        let tab_repositories = self
            .shown
            .tab_list(self.tab)
            .iter()
            .map(|pull_request| &pull_request.repo);
        let listed_repositories = lists
            .iter()
            .chain(&lists.opened)
            .chain(&lists.pinned)
            .map(|pull_request| &pull_request.repo);
        let mut known: Vec<&RepoRef> = Vec::new();
        for repo in tab_repositories
            .chain(listed_repositories)
            .chain(self.watched)
        {
            if !known.iter().any(|seen| seen.is_same_as(repo)) {
                known.push(repo);
            }
        }
        known
    }

    /// The id of the pull request a query naming its repository was opened
    /// as this session, so the Opened group shows it under a new name too.
    fn resolved_id(&self, query: &QueueQuery) -> Option<u64> {
        match query.reference()? {
            PullRequestReference::InRepository { repo, number } => ResolvedTarget::id_of(
                self.resolved,
                &OpenTarget {
                    repo: repo.clone(),
                    number: *number,
                },
            ),
            PullRequestReference::Number(_) => None,
        }
    }
}

/// The queue's search: the query typed in the sidebar's field (session
/// state, never saved), each tab's matches, the opened pull requests that
/// match, and the "Open …" rows for a pull request no tab shows. Worked
/// out by [`Self::update`] when the query or what it searches changes,
/// never while drawing. It narrows only what the tabs show: selection,
/// startup and the refresh keep reading the whole lists.
#[derive(Default)]
pub struct QueueSearch {
    query: QueueQuery,
    /// Each tab's matches while a query is typed; `None` without one (the
    /// tabs show their whole lists).
    matches: Option<SearchMatches>,
    /// The indexes in the opened list of those that match, in order.
    opened: Vec<usize>,
    /// The pull requests the query names that another tab shows.
    tab_targets: Vec<TabTarget>,
    open_targets: Vec<OpenTarget>,
}

impl QueueSearch {
    /// Takes the field's `text` as the query; whether it reads differently
    /// (the results then need [`Self::update`]).
    pub fn set_query(&mut self, text: &str) -> bool {
        let query = QueueQuery::parse(text);
        if query == self.query {
            return false;
        }
        self.query = query;
        true
    }

    pub fn query(&self) -> &QueueQuery {
        &self.query
    }

    /// Each tab's matches while a query is typed.
    pub fn matches(&self) -> Option<&SearchMatches> {
        self.matches.as_ref()
    }

    /// The indexes in the opened list of those the Opened group shows.
    pub fn opened(&self) -> &[usize] {
        &self.opened
    }

    pub fn open_targets(&self) -> &[OpenTarget] {
        &self.open_targets
    }

    /// The "Show … in To review" rows: what the query names, shown in another tab.
    pub fn tab_targets(&self) -> &[TabTarget] {
        &self.tab_targets
    }

    /// Works out the matches and the "Open …" rows of the query in
    /// `searched`; whether anything the rows show changed.
    pub fn update(&mut self, searched: &SearchedLists<'_>) -> bool {
        let query = &self.query;
        let matching = |list: &[PullRequest]| -> Vec<usize> {
            list.iter()
                .enumerate()
                .filter(|(_, pull_request)| query.matches(pull_request))
                .map(|(index, _)| index)
                .collect()
        };

        // Each tab's matches, only while there is a query (else the tabs show their lists).
        let matches = (!query.is_empty()).then(|| SearchMatches {
            authored: matching(searched.shown.tab_list(QueueTab::Authored)),
            review_requested: matching(searched.shown.tab_list(QueueTab::ReviewRequested)),
            others: matching(searched.shown.tab_list(QueueTab::Others)),
            pinned: matching(searched.shown.tab_list(QueueTab::Pinned)),
        });

        // The opened ones that match (all of them without a query), and
        // the one the typed reference was opened as under another name.
        let resolved_id = searched.resolved_id(query);
        let opened: Vec<usize> = searched
            .shown
            .lists
            .opened
            .iter()
            .enumerate()
            .filter(|(_, pull_request)| {
                query.matches(pull_request) || resolved_id == Some(pull_request.id)
            })
            .map(|(index, _)| index)
            .collect();

        // A pull request named by the query that nothing shows can be opened.
        let open_targets = query.reference().map_or_else(Vec::new, |reference| {
            OpenTarget::for_reference(reference, &searched.known_repositories(), |repo, number| {
                searched.is_found(&OpenTarget {
                    repo: repo.clone(),
                    number,
                })
            })
        });

        // A named pull request another tab shows gets a row that goes there.
        let tab_targets = TabTarget::for_query(query, &searched.shown, searched.tab);

        let is_changed = matches != self.matches
            || opened != self.opened
            || tab_targets != self.tab_targets
            || open_targets != self.open_targets;
        self.matches = matches;
        self.opened = opened;
        self.tab_targets = tab_targets;
        self.open_targets = open_targets;
        is_changed
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, User};

    use super::*;
    use crate::review_queue::queue_lists::QueueLists;

    fn repo(name: &str) -> RepoRef {
        RepoRef {
            owner: "octo".into(),
            name: name.into(),
        }
    }

    fn pull_request(name: &str, number: u64, title: &str) -> PullRequest {
        PullRequest {
            id: number,
            number,
            repo: repo(name),
            title: title.into(),
            body: None,
            author: User {
                login: "ana".into(),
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

    /// Mine has widgets#1 "Gadget cache", To review gears#2 "Sprocket",
    /// Others shows tools#3 "Gadget tray", and gears#4 "Old gadget" was opened.
    fn lists() -> QueueLists {
        QueueLists {
            authored: vec![pull_request("widgets", 1, "Gadget cache")],
            review_requested: vec![pull_request("gears", 2, "Sprocket")],
            others: vec![pull_request("tools", 3, "Gadget tray")],
            opened: vec![pull_request("gears", 4, "Old gadget")],
            ..QueueLists::default()
        }
    }

    /// The search of `query` over `lists` in `tab`, with `watched` repositories.
    fn search_in(
        query: &str,
        lists: &QueueLists,
        tab: QueueTab,
        watched: &[RepoRef],
    ) -> QueueSearch {
        let mut search = QueueSearch::default();
        search.set_query(query);
        search.update(&SearchedLists {
            shown: ShownPullRequests {
                lists,
                others_shown: &lists.others,
            },
            tab,
            watched,
            resolved: &[],
        });
        search
    }

    fn target_labels(search: &QueueSearch) -> Vec<String> {
        search
            .open_targets()
            .iter()
            .map(OpenTarget::label)
            .collect()
    }

    /// Without a query every tab shows its list and every opened one shows.
    #[test]
    fn empty_query_narrows_nothing() {
        let lists = lists();
        let search = search_in("", &lists, QueueTab::Authored, &[]);
        assert!(search.matches().is_none());
        assert_eq!(search.opened(), [0]);
        assert_eq!(search.open_targets(), []);
    }

    /// A query narrows every tab and the opened ones alike.
    #[test]
    fn query_narrows_each_tab() {
        let lists = lists();
        let search = search_in("gadget", &lists, QueueTab::Authored, &[]);
        let matches = search.matches().unwrap();
        assert_eq!(matches.of_tab(QueueTab::Authored).len(), 1);
        assert_eq!(
            matches.of_tab(QueueTab::ReviewRequested),
            Vec::<usize>::new()
        );
        assert_eq!(matches.of_tab(QueueTab::Others), [0]);
        assert_eq!(search.opened(), [0]);
        let search = search_in_mine("sprocket", &lists);
        assert_eq!(search.opened(), Vec::<usize>::new());
    }

    fn search_in_mine(query: &str, lists: &QueueLists) -> QueueSearch {
        search_in(query, lists, QueueTab::Authored, &[])
    }

    /// A pull request some tab or the Opened group shows gets no "Open …"
    /// row: a full reference to it finds it, in whichever tab it is.
    #[test]
    fn shown_reference_needs_no_open_row() {
        let lists = lists();
        for query in [
            "octo/gears#2",
            "https://github.com/Octo/Gears/pull/2",
            "octo/gears#4",
        ] {
            let search = search_in_mine(query, &lists);
            assert_eq!(search.open_targets(), [], "{query}");
        }
        let search = search_in_mine("octo/gears#2", &lists);
        let matches = search.matches().unwrap();
        assert_eq!(matches.of_tab(QueueTab::ReviewRequested), [0]);
        assert_eq!(matches.of_tab(QueueTab::Authored), Vec::<usize>::new());
    }

    /// A full reference no tab shows offers that one pull request.
    #[test]
    fn unknown_full_reference_offers_it() {
        let lists = lists();
        let search = search_in_mine("https://github.com/octo/gizmos/pull/9/files", &lists);
        assert_eq!(target_labels(&search), ["octo/gizmos#9"]);
    }

    /// A bare number offers each known repository, the shown tab's first,
    /// then the lists', then the watched ones; one showing it gets none.
    #[test]
    fn bare_number_offers_known_repositories_in_order() {
        let lists = lists();
        let watched = [repo("gizmos"), repo("widgets")];
        let search = search_in("#9", &lists, QueueTab::Others, &watched);
        assert_eq!(
            target_labels(&search),
            [
                "octo/tools#9",
                "octo/widgets#9",
                "octo/gears#9",
                "octo/gizmos#9"
            ]
        );
        let search = search_in("2", &lists, QueueTab::Authored, &watched);
        assert_eq!(
            target_labels(&search),
            ["octo/widgets#2", "octo/tools#2", "octo/gizmos#2"]
        );
    }

    /// A change is reported once: of the results, or of the query's reading.
    #[test]
    fn reports_changes() {
        let lists = lists();
        let searched = SearchedLists {
            shown: ShownPullRequests {
                lists: &lists,
                others_shown: &lists.others,
            },
            tab: QueueTab::Authored,
            watched: &[],
            resolved: &[],
        };
        let mut search = QueueSearch::default();
        // The first update finds the opened one to show; the same again changes nothing.
        assert!(search.update(&searched));
        assert!(!search.update(&searched));
        assert!(search.set_query(" gadget "));
        assert!(!search.set_query("gadget"));
        assert!(search.update(&searched));
        assert!(!search.update(&searched));
    }

    /// `reviewed` and an Others pull request its filter hides have no row,
    /// so a reference to them offers an "Open …" row.
    #[test]
    fn listed_without_a_row_offers_an_open_row() {
        let mut lists = lists();
        lists
            .reviewed
            .push(pull_request("gizmos", 5, "Reviewed gadget"));
        lists
            .others
            .push(pull_request("tools", 6, "Filtered gadget"));
        let others_shown = [lists.others[0].clone()];
        for (query, label) in [
            ("octo/gizmos#5", "octo/gizmos#5"),
            ("octo/tools#6", "octo/tools#6"),
        ] {
            let mut search = QueueSearch::default();
            search.set_query(query);
            search.update(&SearchedLists {
                shown: ShownPullRequests {
                    lists: &lists,
                    others_shown: &others_shown,
                },
                tab: QueueTab::Authored,
                watched: &[],
                resolved: &[],
            });
            assert_eq!(target_labels(&search), [label]);
        }
    }

    /// A reference opened this session as a pull request of a renamed
    /// repository needs no row, and the Opened group shows that pull request.
    #[test]
    fn reference_opened_under_a_new_name_is_found() {
        let lists = lists();
        let resolved = [ResolvedTarget {
            target: OpenTarget {
                repo: repo("old-gears"),
                number: 4,
            },
            pull_request_id: 4,
        }];
        let mut search = QueueSearch::default();
        search.set_query("octo/old-gears#4");
        search.update(&SearchedLists {
            shown: ShownPullRequests {
                lists: &lists,
                others_shown: &lists.others,
            },
            tab: QueueTab::Authored,
            watched: &[],
            resolved: &resolved,
        });
        assert_eq!(search.open_targets(), []);
        assert_eq!(search.opened(), [0]);
    }

    /// A watched repository spelled with other case than a listed one is
    /// still one repository: one "Open …" row, not two.
    #[test]
    fn repositories_differing_in_case_offer_one_row() {
        let lists = lists();
        let watched = [RepoRef {
            owner: "Octo".into(),
            name: "Widgets".into(),
        }];
        let search = search_in("#9", &lists, QueueTab::Authored, &watched);
        assert_eq!(
            target_labels(&search),
            ["octo/widgets#9", "octo/gears#9", "octo/tools#9"]
        );
    }
}
