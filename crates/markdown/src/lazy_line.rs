/// A line the parser read as a lazy continuation of a paragraph inside a quote or list item:
/// it lacks the quote marker or the indentation of at least one block around it, so the line
/// itself does not show that it belongs there (`> quote\nreply` puts `reply` in the quote).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LazyLine {
    /// Where the line starts in the source.
    pub row: usize,
    /// Where the container markers the line does carry end; `row` when it carries none.
    pub markers_end: usize,
}
