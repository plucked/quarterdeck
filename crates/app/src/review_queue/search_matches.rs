use qd_cache::QueueTab;

/// Each tab's pull requests that match the search, as indexes into what
/// the tab shows without a search (`ShownPullRequests::tab_list`), in
/// order: which of the tab's pull requests its rows show while a query is
/// typed. Indexes, so a keystroke copies no pull request.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SearchMatches {
    pub authored: Vec<usize>,
    pub review_requested: Vec<usize>,
    /// Among those the Others filters pass.
    pub others: Vec<usize>,
    pub pinned: Vec<usize>,
}

impl SearchMatches {
    /// The matches of `tab`.
    pub fn of_tab(&self, tab: QueueTab) -> &[usize] {
        match tab {
            QueueTab::Authored => &self.authored,
            QueueTab::ReviewRequested => &self.review_requested,
            QueueTab::Others => &self.others,
            QueueTab::Pinned => &self.pinned,
        }
    }
}
