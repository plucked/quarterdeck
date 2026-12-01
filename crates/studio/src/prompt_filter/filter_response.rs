use super::{FilterIssue, FilterReceipt, FilterStatus};

/// What a mark, unmark or finish call did: its status, the issues of a
/// rejected call (a bounded sample, `issue_count` counts them all), how many
/// files match now out of all candidates, and the receipt once finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterResponse {
    pub status: FilterStatus,
    pub issues: Vec<FilterIssue>,
    pub issue_count: usize,
    pub matched: usize,
    pub total_files: usize,
    pub receipt: Option<FilterReceipt>,
}
