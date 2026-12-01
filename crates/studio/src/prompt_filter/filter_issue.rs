use super::FilterIssueCode;

/// The longest path an issue echoes back, in characters; an unknown path may
/// be arbitrarily long, and the entry's index still points at it exactly.
const MAX_ECHOED_PATH_CHARS: usize = 512;

/// One problem with a mark or unmark call: what is wrong, which entry of the
/// call (0-based) and which path it concerns, and a sentence for the repair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterIssue {
    pub code: FilterIssueCode,
    pub index: Option<usize>,
    pub path: Option<String>,
    pub message: String,
}

impl FilterIssue {
    /// An issue about the whole call, not one entry.
    pub(crate) fn whole_call(code: FilterIssueCode, message: impl Into<String>) -> Self {
        Self {
            code,
            index: None,
            path: None,
            message: message.into(),
        }
    }

    /// An issue about the entry at `index`, echoing its path cut to a bounded length.
    pub(crate) fn entry(
        code: FilterIssueCode,
        index: usize,
        path: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            index: Some(index),
            path: Some(path.chars().take(MAX_ECHOED_PATH_CHARS).collect()),
            message: message.into(),
        }
    }
}
