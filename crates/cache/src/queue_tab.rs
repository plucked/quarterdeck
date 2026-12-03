use crate::PullRequestListKey;

/// Which list the review queue shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueueTab {
    /// The viewer's own open pull requests.
    #[default]
    Authored,
    /// Open pull requests that request the viewer's review.
    ReviewRequested,
    /// Others' open pull requests in the watched repositories.
    Others,
    /// The pull requests the viewer pinned, in the order they were pinned.
    Pinned,
}

impl QueueTab {
    /// Every tab, in the order the queue shows them.
    pub const ALL: [Self; 4] = [
        Self::Authored,
        Self::ReviewRequested,
        Self::Others,
        Self::Pinned,
    ];

    /// The cached list the tab shows.
    pub fn list_key(self) -> PullRequestListKey {
        match self {
            Self::Authored => PullRequestListKey::AUTHORED,
            Self::ReviewRequested => PullRequestListKey::REVIEW_REQUESTED,
            Self::Others => PullRequestListKey::OTHERS,
            Self::Pinned => PullRequestListKey::PINNED,
        }
    }

    /// The value stored in SQLite; the column's CHECK lists the same.
    pub(crate) fn as_sql_text(self) -> &'static str {
        match self {
            Self::Authored => "authored",
            Self::ReviewRequested => "review_requested",
            Self::Others => "others",
            Self::Pinned => "pinned",
        }
    }

    /// Decodes a stored value; `None` for anything else.
    pub(crate) fn from_sql_text(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.as_sql_text() == text)
    }
}
