/// What a conversation on a pull request is about, as GitHub reads it back
/// (`subjectType`): lines of the diff, or the file as a whole.
///
/// A file conversation still reads back with `line: 1` (and `originalLine:
/// 1`, `diffSide: RIGHT`), a placeholder rather than a line, so it is told
/// apart by this type and never by its line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThreadSubjectType {
    /// On a line or a range of lines (`LINE`).
    #[default]
    Line,
    /// On the file as a whole (`FILE`).
    File,
}

impl ThreadSubjectType {
    /// Decodes GitHub's name; anything but `FILE` (`LINE`, a value GitHub
    /// adds later, none) is a line conversation, as every conversation was
    /// before GitHub had file comments.
    pub(crate) fn from_github(value: Option<&str>) -> Self {
        match value {
            Some("FILE") => Self::File,
            _ => Self::Line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only `FILE` reads as a file conversation.
    #[test]
    fn only_file_is_a_file_conversation() {
        assert_eq!(
            ThreadSubjectType::from_github(Some("FILE")),
            ThreadSubjectType::File
        );
        for value in [Some("LINE"), Some("SOMETHING_NEW"), None] {
            assert_eq!(
                ThreadSubjectType::from_github(value),
                ThreadSubjectType::Line
            );
        }
    }
}
