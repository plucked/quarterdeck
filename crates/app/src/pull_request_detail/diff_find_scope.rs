use std::sync::Arc;

use super::scoped_file::ScopedFile;
use qd_cache::DiffLayout;

/// What Find searches: every file the shown diff lists (not hidden by the
/// filters or Hide viewed; a guided step's members), in the order it lists
/// them, collapsed ones included, and the layout their lines show in.
/// Built by `PullRequestDetail::diff_find_scope`; compared after each
/// rebuild of the rows, so a change of files, diffs or layout searches again.
#[derive(Clone, Default)]
pub(super) struct DiffFindScope {
    layout: DiffLayout,
    files: Vec<ScopedFile>,
}

impl DiffFindScope {
    pub fn new(layout: DiffLayout, files: Vec<ScopedFile>) -> Self {
        Self { layout, files }
    }

    pub fn layout(&self) -> DiffLayout {
        self.layout
    }

    /// The searched files, in the diff's order.
    pub fn files(&self) -> &[ScopedFile] {
        &self.files
    }

    /// Whether `other` covers the same files, showing the same diffs, in
    /// the same order and layout: when not, the matches are found again.
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.layout == other.layout
            && self.files.len() == other.files.len()
            && self
                .files
                .iter()
                .zip(&other.files)
                .all(|(one, other)| one.file == other.file && Arc::ptr_eq(&one.diff, &other.diff))
    }
}
