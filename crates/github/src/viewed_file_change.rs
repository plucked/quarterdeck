use crate::ViewedMark;

/// One file's viewed mark to set on GitHub: the path as GitHub names it in
/// the pull request (the file's name after the change) and the mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewedFileChange {
    pub path: String,
    pub mark: ViewedMark,
}
