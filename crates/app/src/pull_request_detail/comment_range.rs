use qd_github::LineSide;

use super::diff_line_ref::DiffLineRef;
use super::head_lines::HeadLines;
use super::loaded_file::LoadedFile;
use super::patch_coverage::PatchCoverage;
use crate::diff_line_sides::line_number_on;

/// The lines the comment being written or edited is about: lines
/// `first..=last` on `side` of the loaded file `file`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentRange {
    pub file: usize,
    pub side: LineSide,
    pub first: u32,
    pub last: u32,
}

impl CommentRange {
    /// Whether the lines are shown together: both ends in one hunk of the
    /// displayed diff on this side, which joins lines revealed from the file
    /// to the hunks they touch. Every such range can take a comment; whether
    /// it also lies in one hunk of GitHub's patch only decides how a GitHub
    /// comment on it is sent.
    pub fn is_shown_together(self, file: &LoadedFile) -> bool {
        self.first <= self.last
            && file.diff.hunks().iter().any(|hunk| {
                let lines = match self.side {
                    LineSide::New => hunk.new_lines(),
                    LineSide::Old => hunk.old_lines(),
                };
                lines.contains(&self.first) && lines.contains(&self.last)
            })
    }

    /// Extends an anchor over the lines shown between it and `at`. Shared
    /// context (from the patch or revealed) can be addressed from either gutter.
    pub fn extended_to(self, at: DiffLineRef, file: &LoadedFile) -> Option<Self> {
        if self.file != at.file {
            return None;
        }
        let point = Self::ending_at(at.file, at.side, at.line, None);
        let (anchor, point) = if self.side == at.side {
            (self, point)
        } else if let Some(point) = point.shared_context_on(self.side, file) {
            (self, point)
        } else {
            (self.shared_context_on(at.side, file)?, point)
        };
        let extended = Self {
            first: anchor.first.min(point.first),
            last: anchor.last.max(point.last),
            ..anchor
        };
        extended.is_shown_together(file).then_some(extended)
    }

    /// Translates an unchanged span when the other endpoint determines which
    /// side GitHub needs: only shown context with numbers at a steady
    /// offset, never a folded whitespace replacement (two different lines).
    fn shared_context_on(self, side: LineSide, file: &LoadedFile) -> Option<Self> {
        let mut first = None;
        for line in file.diff.hunks().iter().flat_map(|hunk| &hunk.lines) {
            let Some(number) = line_number_on(line, self.side) else {
                continue;
            };
            if !(self.first..=self.last).contains(&number) {
                continue;
            }
            if line.origin == qd_diff::LineOrigin::FoldedReplacement {
                return None;
            }
            let other = line_number_on(line, side)?;
            let first = *first.get_or_insert(other);
            if other.checked_sub(first)? != number - self.first {
                return None;
            }
            if number == self.last {
                return Some(Self {
                    side,
                    first,
                    last: other,
                    ..self
                });
            }
        }
        None
    }

    /// The lines a comment on this range is kept on: old-side lines beyond
    /// GitHub's patch whose ends are unchanged lines move to their new-side
    /// twins ([`HeadLines`]), the lines a GitHub file comment's link names
    /// at the head, so the composer, the stored draft, the link and the
    /// card's place agree; every other range stays as it is (inside the
    /// patch the old side is a line conversation's, and an old range ending
    /// on a removed line has no twin).
    pub fn on_head_beyond_patch(self, file: &LoadedFile) -> Self {
        let coverage =
            PatchCoverage::of(file.file.patch.as_deref(), self.side, self.first, self.last);
        match (self.side, coverage) {
            (LineSide::New, _) | (LineSide::Old, PatchCoverage::InPatch) => self,
            (LineSide::Old, PatchCoverage::BeyondPatch) => {
                match HeadLines::of(file, self.side, self.first, self.last) {
                    HeadLines::At { first, last } => Self {
                        side: LineSide::New,
                        first,
                        last,
                        ..self
                    },
                    HeadLines::EndsOnRemovedLine => self,
                }
            }
        }
    }

    /// Whether a clicked gutter line falls within this comment's anchor.
    pub fn contains(self, at: DiffLineRef) -> bool {
        self.file == at.file && self.side == at.side && (self.first..=self.last).contains(&at.line)
    }

    /// A comment under line `line` that starts at `start_line` (or at
    /// `line` itself without one).
    pub fn ending_at(file: usize, side: LineSide, line: u32, start_line: Option<u32>) -> Self {
        Self {
            file,
            side,
            first: start_line.unwrap_or(line),
            last: line,
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::PullRequestFile;

    use super::*;

    /// Two hunks of a ten-line file (lines 2 and 8 changed), the old and new
    /// numbers equal everywhere.
    const PATCH: &str = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -7,3 +7,3 @@\n g\n-h\n+H\n i";
    /// The file after the change.
    const TEXT: &str = "a\nB\nc\nd\ne\nf\ng\nH\ni\nj\n";

    fn file() -> PullRequestFile {
        PullRequestFile {
            filename: "a.txt".into(),
            previous_filename: None,
            status: "modified".into(),
            additions: 2,
            deletions: 2,
            patch: Some(PATCH.into()),
            sha: None,
        }
    }

    /// The file with lines 4–6 revealed, which joins the two hunks.
    fn joined() -> LoadedFile {
        LoadedFile::build_revealing(file(), DiffOptions::default(), TEXT, 4..7).unwrap()
    }

    fn range(side: LineSide, first: u32, last: u32) -> CommentRange {
        CommentRange {
            file: 0,
            side,
            first,
            last,
        }
    }

    /// Lines shown together take a comment whatever GitHub's patch says:
    /// across the former boundary of two hunks joined by revealed lines,
    /// and revealed lines alone; lines not shown between two hunks do not.
    #[test]
    fn ranges_shown_together_take_a_comment() {
        let joined = joined();
        assert!(range(LineSide::New, 3, 7).is_shown_together(&joined));
        assert!(range(LineSide::New, 4, 6).is_shown_together(&joined));
        assert!(range(LineSide::Old, 1, 9).is_shown_together(&joined));
        let apart = LoadedFile::build(file(), DiffOptions::default());
        assert!(!range(LineSide::New, 3, 7).is_shown_together(&apart));
        assert!(!range(LineSide::New, 5, 5).is_shown_together(&apart));
        assert!(range(LineSide::New, 7, 9).is_shown_together(&apart));
    }

    /// Shift-extending reaches over revealed lines into the next hunk, and
    /// revealed context translates to the other side like patch context.
    #[test]
    fn extends_over_revealed_lines() {
        let joined = joined();
        let at = |side, line| DiffLineRef {
            file: 0,
            side,
            line,
        };
        assert_eq!(
            range(LineSide::New, 3, 3).extended_to(at(LineSide::New, 8), &joined),
            Some(range(LineSide::New, 3, 8))
        );
        assert_eq!(
            range(LineSide::Old, 8, 8).extended_to(at(LineSide::New, 5), &joined),
            Some(range(LineSide::Old, 5, 8))
        );
        let apart = LoadedFile::build(file(), DiffOptions::default());
        assert_eq!(
            range(LineSide::New, 3, 3).extended_to(at(LineSide::New, 8), &apart),
            None
        );
    }
}
