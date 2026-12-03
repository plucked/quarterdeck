use std::ops::Range;

/// A line the parser read as a lazy continuation of a paragraph inside a quote or list item:
/// it lacks the quote marker or the indentation of at least one block around it, so the line
/// itself does not show that it belongs there (`> quote\nreply` puts `reply` in the quote).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LazyLine {
    /// Where the line starts in the source.
    pub row: usize,
    /// Where the container markers the line does carry end; `row` when it carries none.
    pub markers_end: usize,
    /// The row that opened the innermost block around the line, from that row's start to where
    /// the block's content begins: `> ` of a quote, `- ` of an item, with the markers of the
    /// blocks around them on that row (`> - ` for an item in a quote).
    pub opening: Range<usize>,
}

impl LazyLine {
    /// Whether the line carries no container marker at all, so nothing on it places it
    /// inside its blocks.
    pub fn has_no_markers(&self) -> bool {
        self.markers_end == self.row
    }
}
