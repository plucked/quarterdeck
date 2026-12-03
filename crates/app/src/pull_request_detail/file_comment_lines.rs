use qd_github::LineSide;

use super::lines_label::lines_label;

/// Which commit a file comment's link names, against the shown revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedCommit {
    /// The shown head, under the file's name: lines of the new side.
    ShownHead,
    /// The shown base, under the file's name before or after a rename:
    /// lines of the old side.
    ShownBase,
    /// Another commit (the pull request moved on): lines of no shown side.
    Other,
}

/// The lines a GitHub comment on a whole file is about, read back from the
/// link leading its first comment: lines `first..=last` at `commit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileCommentLines {
    pub first: u32,
    pub last: u32,
    pub commit: LinkedCommit,
}

impl FileCommentLines {
    /// Where its card sits: under its last line on the shown side the link
    /// names; `None` for a link to another commit, whose lines are not the
    /// shown ones (it shows under the file header, as an outdated
    /// conversation does).
    pub fn anchor(self) -> Option<(LineSide, u32)> {
        match self.commit {
            LinkedCommit::ShownHead => Some((LineSide::New, self.last)),
            LinkedCommit::ShownBase => Some((LineSide::Old, self.last)),
            LinkedCommit::Other => None,
        }
    }

    /// The first line of a range, for the card's tinted span; `None` for one line.
    pub fn start_line(self) -> Option<u32> {
        (self.first < self.last).then_some(self.first)
    }

    /// `Lines 100–110` (`(old)` after it for the shown base), as the card says.
    pub fn label(self) -> String {
        let side = match self.commit {
            LinkedCommit::ShownBase => LineSide::Old,
            LinkedCommit::ShownHead | LinkedCommit::Other => LineSide::New,
        };
        lines_label(side, self.last, self.start_line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(first: u32, last: u32, commit: LinkedCommit) -> FileCommentLines {
        FileCommentLines {
            first,
            last,
            commit,
        }
    }

    /// The head's lines sit on the new side, the base's on the old, another
    /// commit's nowhere; every one says which lines it is about.
    #[test]
    fn anchors_and_labels_by_commit() {
        let head = lines(100, 110, LinkedCommit::ShownHead);
        assert_eq!(head.anchor(), Some((LineSide::New, 110)));
        assert_eq!(head.start_line(), Some(100));
        assert_eq!(head.label(), "Lines 100–110");
        let base = lines(98, 98, LinkedCommit::ShownBase);
        assert_eq!(base.anchor(), Some((LineSide::Old, 98)));
        assert_eq!(base.start_line(), None);
        assert_eq!(base.label(), "Line 98 (old)");
        let other = lines(7, 9, LinkedCommit::Other);
        assert_eq!(other.anchor(), None);
        assert_eq!(other.label(), "Lines 7–9");
    }
}
