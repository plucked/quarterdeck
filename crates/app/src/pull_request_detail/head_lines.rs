use qd_github::LineSide;

use super::loaded_file::LoadedFile;

/// The lines at the shown head that lines of a file stand for. A file
/// comment's link always names lines of the head: old-side numbers in a
/// pull request's patch count from the merge base, and revealed lines are
/// numbered on the old side by an offset from the head's text, so no other
/// commit is sure to show the same lines under those numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadLines {
    /// New-side lines `first..=last`.
    At { first: u32, last: u32 },
    /// An end of the old-side lines is a removed line (or the old half of
    /// a folded whitespace replacement), which the head does not have.
    EndsOnRemovedLine,
}

impl HeadLines {
    /// The head lines for lines `first..=last` on `side` of `loaded`:
    /// new-side lines are themselves; old-side lines are their new-side
    /// twins, when both ends are unchanged lines (every revealed line,
    /// every context line has one). Lines between the ends need no twin:
    /// the span from one end's twin to the other's covers what replaced
    /// the removed lines between them.
    pub fn of(loaded: &LoadedFile, side: LineSide, first: u32, last: u32) -> Self {
        match side {
            LineSide::New => Self::At { first, last },
            LineSide::Old => match (
                loaded.unchanged_new_number(first),
                loaded.unchanged_new_number(last),
            ) {
                (Some(first), Some(last)) if first <= last => Self::At { first, last },
                _ => Self::EndsOnRemovedLine,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::PullRequestFile;

    use super::*;

    /// One hunk where two lines were added: old lines 10–12 are new lines
    /// 10–14 (`b` replaced by three lines), so below it every old number is
    /// two less than the new one.
    const PATCH: &str = "@@ -10,3 +10,5 @@\n a\n-b\n+B\n+B2\n+B3\n c";

    fn loaded() -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: "a.txt".into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 3,
                deletions: 1,
                patch: Some(PATCH.into()),
                sha: None,
            },
            DiffOptions::default(),
        )
    }

    /// New-side lines stand for themselves.
    #[test]
    fn new_lines_are_themselves() {
        assert_eq!(
            HeadLines::of(&loaded(), LineSide::New, 30, 31),
            HeadLines::At {
                first: 30,
                last: 31
            }
        );
    }

    /// Old-side unchanged lines, hidden or context, become their new-side
    /// twins at the offset where they lie: a range from context above the
    /// change to a hidden line below it too.
    #[test]
    fn old_unchanged_lines_become_their_twins() {
        let loaded = loaded();
        assert_eq!(
            HeadLines::of(&loaded, LineSide::Old, 20, 20),
            HeadLines::At {
                first: 22,
                last: 22
            }
        );
        assert_eq!(
            HeadLines::of(&loaded, LineSide::Old, 3, 3),
            HeadLines::At { first: 3, last: 3 }
        );
        assert_eq!(
            HeadLines::of(&loaded, LineSide::Old, 10, 20),
            HeadLines::At {
                first: 10,
                last: 22
            }
        );
    }

    /// An end on a removed line has no twin.
    #[test]
    fn an_end_on_a_removed_line_has_none() {
        let loaded = loaded();
        assert_eq!(
            HeadLines::of(&loaded, LineSide::Old, 11, 20),
            HeadLines::EndsOnRemovedLine
        );
        assert_eq!(
            HeadLines::of(&loaded, LineSide::Old, 5, 11),
            HeadLines::EndsOnRemovedLine
        );
    }
}
