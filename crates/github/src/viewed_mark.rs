/// The viewer's per-file "Viewed" checkbox on a pull request, as GitHub keeps
/// it for each viewer: checked or cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewedMark {
    /// The file is marked viewed (`markFileAsViewed`).
    Viewed,
    /// The file's viewed mark is cleared (`unmarkFileAsViewed`).
    Unviewed,
}

impl ViewedMark {
    /// The GraphQL mutation field that sets this mark.
    pub(crate) fn mutation_field(self) -> &'static str {
        match self {
            Self::Viewed => "markFileAsViewed",
            Self::Unviewed => "unmarkFileAsViewed",
        }
    }
}
