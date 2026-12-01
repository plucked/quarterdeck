/// How one file shows, as decided by the view that owns the file list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileDiffState {
    /// Only the header shows.
    pub is_collapsed: bool,
    /// The user marked the file as viewed at its current patch.
    pub is_viewed: bool,
    /// The user marked the file as viewed at an earlier patch: it changed
    /// since, so it is not viewed and its header says so.
    pub is_changed_since_viewed: bool,
}
