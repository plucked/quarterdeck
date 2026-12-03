use std::ops::Range;

/// What Return or Shift-Return writes in a list or quote: one source replacement and the
/// caret's byte offset within it, applied as one undo step.
pub(super) struct BreakEdit {
    pub(super) source: Range<usize>,
    pub(super) replacement: String,
    pub(super) caret: usize,
}
