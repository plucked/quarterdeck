use qd_cache::QueueTab;

use super::queue_row::QueueRow;

/// Where a pull request row sits, which decides whether the row names its
/// repository itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowPlacement {
    /// Under its repository's header (Mine, To review, Others): the header
    /// names the repository.
    UnderHeader,
    /// In a flat list without repository headers (the Opened group, the
    /// Pinned tab): nothing around the row names its repository.
    Flat,
}

impl RowPlacement {
    /// Where `row` of `tab` places its pull request: an opened row and a
    /// Pinned tab row are flat, the other tabs' pull request rows sit under
    /// their repository; `None` for a row that is no pull request row
    /// (headers, stack layers, which draw their own number, notes, search
    /// rows).
    pub fn of(tab: QueueTab, row: &QueueRow) -> Option<Self> {
        match (row, tab) {
            (QueueRow::Opened(_), _) | (QueueRow::PullRequest(_), QueueTab::Pinned) => {
                Some(Self::Flat)
            }
            (
                QueueRow::PullRequest(_),
                QueueTab::Authored | QueueTab::ReviewRequested | QueueTab::Others,
            ) => Some(Self::UnderHeader),
            (
                QueueRow::RepoHeader(_)
                | QueueRow::StackHeader(_)
                | QueueRow::Layer { .. }
                | QueueRow::OthersFilter(_)
                | QueueRow::NothingShown(_)
                | QueueRow::TabTarget(_)
                | QueueRow::OpenTarget(_)
                | QueueRow::OpenedHeader { .. }
                | QueueRow::NoMatches
                | QueueRow::PinnedHint,
                _,
            ) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opened rows and the Pinned tab's rows are flat; the other tabs' pull
    /// request rows sit under a header; other rows have no placement.
    #[test]
    fn flat_rows_are_opened_and_pinned_ones() {
        let pull_request = QueueRow::PullRequest(0);
        assert_eq!(
            RowPlacement::of(QueueTab::Pinned, &pull_request),
            Some(RowPlacement::Flat)
        );
        for tab in [
            QueueTab::Authored,
            QueueTab::ReviewRequested,
            QueueTab::Others,
        ] {
            assert_eq!(
                RowPlacement::of(tab, &pull_request),
                Some(RowPlacement::UnderHeader)
            );
            assert_eq!(
                RowPlacement::of(tab, &QueueRow::Opened(0)),
                Some(RowPlacement::Flat)
            );
        }
        assert_eq!(
            RowPlacement::of(QueueTab::Pinned, &QueueRow::PinnedHint),
            None
        );
    }
}
