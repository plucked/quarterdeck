/// Where a Find occurrence sits in one file's displayed diff, in reading
/// order: its hunk, its row in the hunk, its column, then its first byte.
/// Built from the file's diff, not from the pane's rows, so it holds for a
/// collapsed file and survives any rebuild of the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DiffFindOrder {
    pub hunk: usize,
    /// The line's index in the hunk (unified), or the first line index its
    /// split row shows (`old`, else `new`); both grow down the hunk.
    pub row: usize,
    /// 0 for the unified or old column, 1 for the new column.
    pub column: usize,
    /// The occurrence's first byte in its line.
    pub start: usize,
}

impl DiffFindOrder {
    /// The start of row `row` of hunk `hunk`: before every occurrence on it.
    pub fn row_start(hunk: usize, row: usize) -> Self {
        Self {
            hunk,
            row,
            column: 0,
            start: 0,
        }
    }
}
