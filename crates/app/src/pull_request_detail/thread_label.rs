use qd_github::{ReviewThread, ThreadSubjectType};

use super::card_place::CardPlace;
use super::file_comment_lines::FileCommentLines;
use super::lines_label::lines_label;

/// What a GitHub conversation's card says about the lines it is on, beside
/// its badges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadLabel {
    /// Nothing: it sits under its line, or is outdated (its badge says so).
    None,
    /// `Line 412`: a conversation on lines that sits under the file header
    /// because the diff does not show its line (made on GitHub's website
    /// outside the hunks, the context not revealed).
    Lines(String),
    /// A conversation on the whole file, with the lines its link names
    /// (`Lines 100–110`) when it leads with one.
    FileComment(Option<String>),
}

impl ThreadLabel {
    /// The label of `thread`, whose file comment links `lines` (when read
    /// back), its card sitting at `place`.
    pub fn decide(
        thread: &ReviewThread,
        lines: Option<FileCommentLines>,
        place: CardPlace,
    ) -> Self {
        match (thread.subject_type, place, thread.is_outdated, thread.line) {
            (ThreadSubjectType::File, _, _, _) => {
                Self::FileComment(lines.map(FileCommentLines::label))
            }
            (ThreadSubjectType::Line, CardPlace::UnderHeader, false, Some(line)) => {
                Self::Lines(lines_label(thread.side, line, thread.start_line))
            }
            (ThreadSubjectType::Line, CardPlace::OnLine, _, _)
            | (ThreadSubjectType::Line, CardPlace::UnderHeader, true, _)
            | (ThreadSubjectType::Line, CardPlace::UnderHeader, false, None) => Self::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{LineSide, ThreadPermissions};

    use super::*;
    use crate::pull_request_detail::file_comment_lines::LinkedCommit;

    fn thread(
        subject_type: ThreadSubjectType,
        line: Option<u32>,
        is_outdated: bool,
    ) -> ReviewThread {
        ReviewThread {
            id: "T".into(),
            path: "a.rs".into(),
            subject_type,
            side: LineSide::New,
            line,
            start_line: None,
            original_line: line,
            is_resolved: false,
            is_outdated,
            permissions: ThreadPermissions::default(),
            comments: vec![],
        }
    }

    /// A line conversation under the header whose line the diff does not
    /// show says its line; under its line, or outdated, nothing.
    #[test]
    fn a_line_conversation_off_the_shown_lines_says_its_line() {
        let website = thread(ThreadSubjectType::Line, Some(412), false);
        assert_eq!(
            ThreadLabel::decide(&website, None, CardPlace::UnderHeader),
            ThreadLabel::Lines("Line 412".into())
        );
        assert_eq!(
            ThreadLabel::decide(&website, None, CardPlace::OnLine),
            ThreadLabel::None
        );
        let outdated = thread(ThreadSubjectType::Line, None, true);
        assert_eq!(
            ThreadLabel::decide(&outdated, None, CardPlace::UnderHeader),
            ThreadLabel::None
        );
    }

    /// A file conversation is marked as one wherever it sits, with the
    /// lines its link names, anchored or not (another commit's said so).
    #[test]
    fn a_file_conversation_says_its_linked_lines() {
        let file = thread(ThreadSubjectType::File, Some(1), false);
        let lines = |commit| FileCommentLines {
            first: 100,
            last: 110,
            commit,
        };
        assert_eq!(
            ThreadLabel::decide(
                &file,
                Some(lines(LinkedCommit::ShownHead)),
                CardPlace::OnLine
            ),
            ThreadLabel::FileComment(Some("Lines 100–110".into()))
        );
        assert_eq!(
            ThreadLabel::decide(
                &file,
                Some(lines(LinkedCommit::Other)),
                CardPlace::UnderHeader
            ),
            ThreadLabel::FileComment(Some("Lines 100–110 at another commit".into()))
        );
        assert_eq!(
            ThreadLabel::decide(&file, None, CardPlace::UnderHeader),
            ThreadLabel::FileComment(None)
        );
    }
}
