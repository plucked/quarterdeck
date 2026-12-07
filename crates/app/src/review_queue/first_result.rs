use qd_github::PullRequest;

use super::queue_query::QueueQuery;
use super::queue_row::QueueRow;

/// What Return in the search field opens. For a query naming a pull
/// request (`#12`, `owner/name#12`, a link; a bare number names it in
/// every known repository): (1) the row showing exactly that one in the
/// shown tab or the Opened group; (2) its "Show … in To review" row, which
/// switches to the other tab showing it (Mine, To review, Others, Pinned
/// in that order); (3) its "Open …" row; (4) the first other match (a number
/// matches inside longer numbers, so `#12` also shows `#120`). For words:
/// the first row showing a matching pull request, else the first "Open …"
/// row. A dimmed stack layer outside the matches never counts. The rows
/// on screen hold all of these, so what Return does is always one of them.
#[derive(Debug, PartialEq, Eq)]
pub enum FirstResult {
    /// A pull request of the shown tab, by its index in the tab's list.
    Shown(usize),
    /// An opened pull request, by its id.
    Opened(u64),
    /// A "Show … in To review" row, by its index in the search's tab targets.
    TabTarget(usize),
    /// An "Open …" row, by its index in the search's targets.
    OpenTarget(usize),
    /// No row shows a pull request.
    Nothing,
}

impl FirstResult {
    /// Decides from the sidebar's `rows`, top to bottom, for `query`;
    /// `pull_request_at` is what a row shows (`None` for headers, notes,
    /// "Open …" rows and dimmed layers).
    pub fn decide<'rows>(
        rows: &[QueueRow],
        query: &QueueQuery,
        pull_request_at: impl Fn(&QueueRow) -> Option<&'rows PullRequest>,
    ) -> Self {
        // The rows showing a pull request, as what Return would open.
        let results = || {
            rows.iter().filter_map(|row| {
                let result = match row {
                    QueueRow::PullRequest(index)
                    | QueueRow::Layer {
                        listed: Some(index),
                        ..
                    } => Self::Shown(*index),
                    QueueRow::Opened(_) => Self::Opened(pull_request_at(row)?.id),
                    QueueRow::RepoHeader(_)
                    | QueueRow::StackHeader(_)
                    | QueueRow::Layer { listed: None, .. }
                    | QueueRow::OthersFilter(_)
                    | QueueRow::NothingShown(_)
                    | QueueRow::TabTarget(_)
                    | QueueRow::OpenTarget(_)
                    | QueueRow::OpenedHeader { .. }
                    | QueueRow::NoMatches
                    | QueueRow::PinnedHint => return None,
                };
                Some((result, pull_request_at(row)?))
            })
        };
        let referenced = results()
            .find(|(_, pull_request)| query.is_referenced(pull_request))
            .map(|(result, _)| result);
        let tab_target = rows.iter().find_map(|row| match row {
            QueueRow::TabTarget(index) => Some(Self::TabTarget(*index)),
            _ => None,
        });
        let open_target = rows.iter().find_map(|row| match row {
            QueueRow::OpenTarget(index) => Some(Self::OpenTarget(*index)),
            _ => None,
        });
        let first = results().next().map(|(result, _)| result);

        // A named pull request: its row here, then in another tab, then its "Open …" row, then the rest.
        let ranked = match query.reference() {
            Some(_) => referenced.or(tab_target).or(open_target).or(first),
            None => first.or(open_target),
        };
        ranked.unwrap_or(Self::Nothing)
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;
    use crate::review_queue::stack_key::StackKey;

    fn pull_request(number: u64) -> PullRequest {
        PullRequest {
            id: number + 1000,
            number,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: "Gadget".into(),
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

    fn key() -> StackKey {
        StackKey {
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            number: 9,
            branch_root: false,
        }
    }

    /// Return for `query` over `rows`, where the tab's list is `shown` and
    /// the opened list `opened`.
    fn decide(
        query: &str,
        rows: &[QueueRow],
        shown: &[PullRequest],
        opened: &[PullRequest],
    ) -> FirstResult {
        FirstResult::decide(rows, &QueueQuery::parse(query), |row| match row {
            QueueRow::PullRequest(index)
            | QueueRow::Layer {
                listed: Some(index),
                ..
            } => shown.get(*index),
            QueueRow::Opened(index) => opened.get(*index),
            _ => None,
        })
    }

    /// For words, the first matching pull request wins over "Open …" rows
    /// above it; dimmed layers and headers are skipped.
    #[test]
    fn words_take_the_first_pull_request_row() {
        let shown = [pull_request(1), pull_request(2), pull_request(3)];
        let rows = [
            QueueRow::Layer {
                key: key(),
                entry: 0,
                listed: None,
            },
            QueueRow::Layer {
                key: key(),
                entry: 1,
                listed: Some(2),
            },
            QueueRow::PullRequest(0),
        ];
        assert_eq!(decide("gadget", &rows, &shown, &[]), FirstResult::Shown(2));
        let opened = [pull_request(7)];
        let rows = [
            QueueRow::OpenedHeader {
                pull_requests: 1,
                is_collapsed: false,
            },
            QueueRow::Opened(0),
            QueueRow::PullRequest(0),
        ];
        assert_eq!(
            decide("gadget", &rows, &shown, &opened),
            FirstResult::Opened(1007)
        );
    }

    /// `#12` with #12 in no tab but #120 shown opens the "Open …" row, not #120.
    #[test]
    fn number_prefers_its_open_row_over_a_longer_number() {
        let shown = [pull_request(120)];
        let rows = [QueueRow::OpenTarget(0), QueueRow::PullRequest(0)];
        assert_eq!(
            decide("#12", &rows, &shown, &[]),
            FirstResult::OpenTarget(0)
        );
    }

    /// The exactly named pull request wins over rows above it, in the tab
    /// or the Opened group; in a named repository only there.
    #[test]
    fn exact_pull_request_ranks_first() {
        let shown = [pull_request(120), pull_request(12)];
        let rows = [
            QueueRow::OpenTarget(0),
            QueueRow::PullRequest(0),
            QueueRow::PullRequest(1),
        ];
        assert_eq!(decide("12", &rows, &shown, &[]), FirstResult::Shown(1));
        assert_eq!(
            decide("octo/widgets#12", &rows, &shown, &[]),
            FirstResult::Shown(1)
        );
        assert_eq!(
            decide("octo/gears#12", &rows, &shown, &[]),
            FirstResult::OpenTarget(0)
        );
        let opened = [pull_request(12)];
        let rows = [QueueRow::Opened(0), QueueRow::PullRequest(0)];
        assert_eq!(
            decide("#12", &rows, &shown, &opened),
            FirstResult::Opened(1012)
        );
    }

    /// Without an exact row or an "Open …" row, a named number takes the
    /// first other match; with nothing at all, nothing.
    #[test]
    fn falls_back_to_other_matches_then_nothing() {
        let shown = [pull_request(120)];
        assert_eq!(
            decide("#12", &[QueueRow::PullRequest(0)], &shown, &[]),
            FirstResult::Shown(0)
        );
        assert_eq!(
            decide("#12", &[QueueRow::NoMatches], &shown, &[]),
            FirstResult::Nothing
        );
        assert_eq!(
            decide("gadget", &[QueueRow::OpenTarget(1)], &shown, &[]),
            FirstResult::OpenTarget(1)
        );
    }

    /// The reviewed case: `#12` in Mine, the exact `a#12` in To review,
    /// `#120` in Mine, another repository's Open row: Return goes to To
    /// review's `#12`, not the Open row and not `#120`.
    #[test]
    fn exact_one_in_another_tab_ranks_before_open_rows() {
        let shown = [pull_request(120)];
        let rows = [
            QueueRow::TabTarget(0),
            QueueRow::OpenTarget(0),
            QueueRow::PullRequest(0),
        ];
        assert_eq!(decide("#12", &rows, &shown, &[]), FirstResult::TabTarget(0));
    }

    /// The exact one in the shown tab or the Opened group still comes
    /// before another tab's.
    #[test]
    fn exact_one_here_ranks_before_another_tab() {
        let shown = [pull_request(12)];
        let rows = [
            QueueRow::TabTarget(0),
            QueueRow::OpenTarget(0),
            QueueRow::PullRequest(0),
        ];
        assert_eq!(decide("#12", &rows, &shown, &[]), FirstResult::Shown(0));
        let opened = [pull_request(12)];
        let rows = [QueueRow::TabTarget(0), QueueRow::Opened(0)];
        assert_eq!(
            decide("#12", &rows, &[], &opened),
            FirstResult::Opened(1012)
        );
    }

    /// Words never go to another tab: the first match, then an Open row.
    #[test]
    fn words_ignore_tab_rows() {
        let shown = [pull_request(1)];
        let rows = [QueueRow::TabTarget(0), QueueRow::PullRequest(0)];
        assert_eq!(decide("gadget", &rows, &shown, &[]), FirstResult::Shown(0));
    }
}
