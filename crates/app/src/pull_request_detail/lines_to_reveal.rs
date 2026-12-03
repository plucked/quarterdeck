use std::ops::Range;

use qd_github::LineSide;

use super::loaded_file::LoadedFile;
use crate::diff_line_sides::line_number_on;

/// Lines shown above and below a card's lines when Show in file reveals them.
const SHOWN_AROUND: u32 = 3;

/// The lines (new-side numbers, end excluded) Show in file reveals for a
/// card about lines `first..=last` on `side` of `loaded` whose last line the
/// diff hides: those lines and `SHOWN_AROUND` around them, so the card can
/// sit under its line. `None` when the last line is in no gap: shown
/// already, or not in the file (an added, deleted or binary file has no
/// gaps). Old-side numbers become new ones by their gap's offset (nothing
/// changes in a gap); a first line shown in a hunk by its row.
pub fn lines_to_reveal(
    loaded: &LoadedFile,
    side: LineSide,
    first: u32,
    last: u32,
) -> Option<Range<u32>> {
    let last_new = hidden_new_line(loaded, side, last)?;
    let first_new = hidden_new_line(loaded, side, first)
        .or_else(|| shown_new_line(loaded, side, first))
        .unwrap_or(last_new)
        .min(last_new);
    let start = first_new.saturating_sub(SHOWN_AROUND).max(1);
    Some(start..last_new.saturating_add(SHOWN_AROUND + 1))
}

/// Line `number` of `side`'s new-side number when a gap of `loaded` hides it.
fn hidden_new_line(loaded: &LoadedFile, side: LineSide, number: u32) -> Option<u32> {
    loaded.gaps().iter().find_map(|gap| {
        let new = match side {
            LineSide::New => number,
            LineSide::Old => u32::try_from(i64::from(number) - gap.old_offset).ok()?,
        };
        let is_hidden = new >= gap.new_start && gap.new_end.is_none_or(|end| new < end);
        is_hidden.then_some(new)
    })
}

/// Line `number` of `side`'s new-side number when the shown diff has it.
fn shown_new_line(loaded: &LoadedFile, side: LineSide, number: u32) -> Option<u32> {
    loaded
        .diff
        .hunks()
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .find(|line| line_number_on(line, side) == Some(number))
        .and_then(|line| line.new_number)
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::PullRequestFile;

    use super::*;

    /// Two hunks of a twenty-line file: new lines 1–3 and 9–11, the second
    /// two lines lower on the new side (two lines added at 9–10).
    const PATCH: &str = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -7,2 +9,4 @@\n g\n+x\n+y\n h";

    fn file(status: &str, patch: Option<&str>) -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: "a.txt".into(),
                previous_filename: None,
                status: status.into(),
                additions: 3,
                deletions: 1,
                patch: patch.map(str::to_owned),
                sha: None,
            },
            DiffOptions::default(),
        )
    }

    /// A hidden line between the hunks reveals it and three lines around,
    /// clipped at the top of the file; one below the last hunk too, its end
    /// still unknown.
    #[test]
    fn reveals_hidden_lines_with_some_around() {
        let loaded = file("modified", Some(PATCH));
        assert_eq!(lines_to_reveal(&loaded, LineSide::New, 6, 6), Some(3..10));
        assert_eq!(lines_to_reveal(&loaded, LineSide::New, 5, 7), Some(2..11));
        assert_eq!(
            lines_to_reveal(&loaded, LineSide::New, 40, 40),
            Some(37..44)
        );
    }

    /// Old-side lines map to the new side by their gap's offset; a range
    /// starting on a shown line reaches back to it.
    #[test]
    fn maps_old_lines_and_shown_starts() {
        let loaded = file("modified", Some(PATCH));
        assert_eq!(lines_to_reveal(&loaded, LineSide::Old, 5, 5), Some(4..11));
        assert_eq!(
            lines_to_reveal(&loaded, LineSide::Old, 20, 20),
            Some(21..28)
        );
        assert_eq!(lines_to_reveal(&loaded, LineSide::New, 3, 5), Some(1..9));
    }

    /// Nothing to reveal for shown lines, or in files without gaps.
    #[test]
    fn nothing_for_shown_lines_or_files_without_gaps() {
        let loaded = file("modified", Some(PATCH));
        assert_eq!(lines_to_reveal(&loaded, LineSide::New, 2, 2), None);
        assert_eq!(lines_to_reveal(&loaded, LineSide::New, 4, 9), None);
        for added in [
            file("added", Some("@@ -0,0 +1,2 @@\n+a\n+b")),
            file("modified", None),
        ] {
            assert_eq!(lines_to_reveal(&added, LineSide::New, 5, 5), None);
        }
    }
}
