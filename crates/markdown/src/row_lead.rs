use std::ops::Range;

/// What the rich surface shows before a lazy continuation line that carries no container
/// marker (`reply` in `> quote\nreply`): the prefix its innermost block shows on its first row
/// (`│ `), so the line reads as inside that block. A decoration of the row: it covers no
/// source bytes and is not part of the displayed text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowLead {
    /// Where the line starts in the displayed text.
    pub line_start: usize,
    /// The block's displayed prefix, a range of the displayed text on its first row.
    pub prefix: Range<usize>,
}
