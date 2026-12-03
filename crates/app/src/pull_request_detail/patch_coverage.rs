use qd_diff::RawPatchLine;
use qd_github::LineSide;

/// Where lines a comment is on lie against GitHub's patch of their file:
/// wholly inside one of its hunks on their side, the only place GitHub's API
/// takes a line comment, or beyond it (lines revealed from the file, or a
/// range over a former hunk boundary). Every comment target is decided here
/// once; how a GitHub comment is sent, the composer's notice and a draft's
/// mark all read this decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchCoverage {
    /// Lines `first..=last` are all in one hunk of the patch on their side.
    InPatch,
    /// Some of the lines are outside every hunk, or they span two hunks.
    BeyondPatch,
}

impl PatchCoverage {
    /// Where lines `first..=last` on `side` lie against `patch`, the file's
    /// patch as GitHub sent it (read raw, so whitespace folding in the
    /// shown diff changes nothing); a file without one has no lines in it.
    /// A hunk's lines on one side are consecutive, so both ends in the same
    /// hunk means every line between is too.
    pub fn of(patch: Option<&str>, side: LineSide, first: u32, last: u32) -> Self {
        let Some(patch) = patch else {
            return Self::BeyondPatch;
        };
        let hunk_of = |number: u32| {
            RawPatchLine::in_patch(patch)
                .find(|line| number_on(line, side) == Some(number))
                .map(|line| line.hunk())
        };
        match (first <= last, hunk_of(first), hunk_of(last)) {
            (true, Some(first_hunk), Some(last_hunk)) if first_hunk == last_hunk => Self::InPatch,
            _ => Self::BeyondPatch,
        }
    }
}

/// A raw patch line's number on `side`.
fn number_on(line: &RawPatchLine<'_>, side: LineSide) -> Option<u32> {
    match side {
        LineSide::Old => line.old_number,
        LineSide::New => line.new_number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two hunks: new lines 1–3 (line 2 changed) and 7–9 (line 8 changed);
    /// old numbers the same.
    const PATCH: &str = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -7,3 +7,3 @@\n g\n-h\n+H\n i";

    fn coverage(side: LineSide, first: u32, last: u32) -> PatchCoverage {
        PatchCoverage::of(Some(PATCH), side, first, last)
    }

    /// A line or a range in one hunk is in the patch, on either side.
    #[test]
    fn lines_in_one_hunk_are_in_the_patch() {
        assert_eq!(coverage(LineSide::New, 2, 2), PatchCoverage::InPatch);
        assert_eq!(coverage(LineSide::New, 1, 3), PatchCoverage::InPatch);
        assert_eq!(coverage(LineSide::New, 7, 9), PatchCoverage::InPatch);
        assert_eq!(coverage(LineSide::Old, 8, 8), PatchCoverage::InPatch);
        assert_eq!(coverage(LineSide::Old, 1, 2), PatchCoverage::InPatch);
    }

    /// A revealed line, a range of revealed lines, a range into revealed
    /// lines and one across two hunks joined by revealed lines lie beyond.
    #[test]
    fn revealed_lines_and_ranges_across_hunks_lie_beyond() {
        assert_eq!(coverage(LineSide::New, 5, 5), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::New, 4, 6), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::New, 3, 4), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::New, 3, 7), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::Old, 2, 8), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::New, 10, 10), PatchCoverage::BeyondPatch);
        assert_eq!(coverage(LineSide::New, 3, 1), PatchCoverage::BeyondPatch);
    }

    /// Each side has its own numbers: a removed line exists only on the old
    /// side, an added one only on the new.
    #[test]
    fn each_side_reads_its_own_numbers() {
        let patch = "@@ -10,2 +20,3 @@\n context\n-gone\n+new one\n+new two";
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::Old, 10, 11),
            PatchCoverage::InPatch
        );
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::New, 20, 22),
            PatchCoverage::InPatch
        );
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::Old, 20, 20),
            PatchCoverage::BeyondPatch
        );
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::New, 12, 12),
            PatchCoverage::BeyondPatch
        );
    }

    /// Whitespace folding is a display matter: the raw patch decides, so a
    /// folded replacement's lines stay in the patch on both sides.
    #[test]
    fn folded_replacements_stay_in_the_patch() {
        let patch = "@@ -10,3 +20,3 @@\n- let value = 1;\n+let value = 1;\n shared context\n-old value\n+new value";
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::Old, 10, 10),
            PatchCoverage::InPatch
        );
        assert_eq!(
            PatchCoverage::of(Some(patch), LineSide::New, 20, 22),
            PatchCoverage::InPatch
        );
    }

    /// A file without a patch has no lines in it.
    #[test]
    fn no_patch_has_nothing_in_it() {
        assert_eq!(
            PatchCoverage::of(None, LineSide::New, 1, 1),
            PatchCoverage::BeyondPatch
        );
    }
}
