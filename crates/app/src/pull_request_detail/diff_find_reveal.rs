/// How far Find goes to show the selected match: the one rule for a
/// changed query, a rescope and an explicit step. Typing never unfolds a
/// file; only Return, Next and Previous do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiffFindReveal {
    /// Leave the view as it is: the shown files changed under the selection.
    Stay,
    /// Scroll to the match when its line has a row. A match in a collapsed
    /// file stays folded (it counts, and the bar names its file).
    ScrollIfShown,
    /// Expand the match's collapsed file if needed (a very large one
    /// included: the step is a deliberate jump), then scroll to it.
    UnfoldAndScroll,
}
