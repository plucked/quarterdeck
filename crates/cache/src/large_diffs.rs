/// How a file with a large diff starts in a review: shown like any other
/// file, or folded to its header and a note offering to show it. The app
/// decides which diffs count as large.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LargeDiffs {
    /// Large diffs start expanded.
    #[default]
    Shown,
    /// Large diffs start collapsed, until shown by hand.
    Collapsed,
}

impl LargeDiffs {
    const ALL: [Self; 2] = [Self::Shown, Self::Collapsed];

    /// The value stored in SQLite; the table's CHECK constraint lists the same values.
    pub(crate) fn as_sql_text(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Collapsed => "collapsed",
        }
    }

    /// Decodes a stored value; `None` for anything else.
    pub(crate) fn from_sql_text(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|large_diffs| large_diffs.as_sql_text() == text)
    }
}
