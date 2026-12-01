/// Why an open Find bar closes: the only reasons it does. Moving between
/// files, folding, marking viewed, filters and settings changes never close
/// it; they search the shown diff again instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiffFindEnd {
    /// Escape or Done: keyboard focus goes back to the diff.
    Dismissed,
    /// Another review shows: another pull request, target or version (a
    /// load of files), or another view tab.
    ReviewChanged,
    /// The diff Find searched gave way: a content search preview shows in its place.
    TargetGone,
}
