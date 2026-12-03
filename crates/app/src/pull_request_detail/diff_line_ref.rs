use qd_diff::{DiffLine, LineOrigin};
use qd_github::LineSide;

use crate::diff_line_sides::line_number_on;
use crate::diff_view::DiffSide;

/// One line of the diff a comment can sit under: line `line` on `side` of
/// the loaded file `file`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiffLineRef {
    pub file: usize,
    pub side: LineSide,
    pub line: u32,
}

impl DiffLineRef {
    /// The line a comment on the displayed cell in `column` is on: the new
    /// side for shared context (a patch line or one revealed from the file)
    /// or a unified row with two numbers, else the side the cell has.
    pub fn on_line(file: usize, column: DiffSide, line: &DiffLine) -> Option<Self> {
        [LineSide::New, LineSide::Old].into_iter().find_map(|side| {
            let line = Self::comment_number(line, column, side)?;
            Some(Self { file, side, line })
        })
    }

    /// The number on `side` a comment on the displayed cell in `column` can
    /// use: every shown line has one on each side it shows, revealed lines
    /// included. A folded whitespace replacement pairs two different lines,
    /// so each of its split cells offers only its own side's number.
    pub fn comment_number(line: &DiffLine, column: DiffSide, side: LineSide) -> Option<u32> {
        match (line.origin, column, side) {
            (LineOrigin::FoldedReplacement, DiffSide::Old, LineSide::New)
            | (LineOrigin::FoldedReplacement, DiffSide::New, LineSide::Old) => None,
            _ => line_number_on(line, side),
        }
    }
}
