use super::place_in_file::PlaceInFile;

/// A place in the shown diff: a file and where in it the reader is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DiffFindPlace {
    pub file: usize,
    pub within: PlaceInFile,
}
