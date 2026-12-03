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

/// The Outdated badge of `thread`, when GitHub says it is outdated: a
/// conversation on lines names the line it was on (`Outdated (was line
/// 12)`); one on the whole file says only `Outdated`, since its
/// `original_line` is GitHub's placeholder 1 (its linked lines show in its
/// label instead).
pub fn outdated_badge(thread: &ReviewThread) -> Option<String> {
    if !thread.is_outdated {
        return None;
    }
    match (thread.subject_type, thread.original_line) {
        (ThreadSubjectType::Line, Some(line)) => Some(format!("Outdated (was line {line})")),
        (ThreadSubjectType::Line, None) | (ThreadSubjectType::File, _) => {
            Some("Outdated".to_owned())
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

    /// An outdated line conversation names the line it was on; an outdated
    /// file conversation says only Outdated (never GitHub's placeholder
    /// line 1); a current one has no badge.
    #[test]
    fn outdated_badges_name_only_real_lines() {
        assert_eq!(
            outdated_badge(&thread(ThreadSubjectType::Line, Some(12), true)),
            Some("Outdated (was line 12)".into())
        );
        assert_eq!(
            outdated_badge(&thread(ThreadSubjectType::File, Some(1), true)),
            Some("Outdated".into())
        );
        assert_eq!(
            outdated_badge(&thread(ThreadSubjectType::Line, Some(12), false)),
            None
        );
    }
}
