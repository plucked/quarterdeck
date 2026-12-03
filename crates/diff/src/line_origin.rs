/// Where a diff line comes from: the patch, or the file's text shown
/// around the patch's hunks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineOrigin {
    /// A line of GitHub's patch: changed, or context the patch carries.
    #[default]
    Patch,
    /// Two lines from different positions in the original patch paired as
    /// context when whitespace is ignored. Each number still identifies a
    /// separate side of the original patch.
    FoldedReplacement,
    /// An unchanged line revealed from the file's text, outside the patch.
    /// It takes comments like any shown line; GitHub's API takes none on it
    /// as a line comment, so the app sends one there as a comment on the
    /// file that links the lines.
    FileText,
}
