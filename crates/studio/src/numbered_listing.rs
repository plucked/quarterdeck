use std::fmt::Write as _;

use qd_diff::{DiffLineKind, FileDiff};

/// Width of each line-number column in the listing.
const LINE_NUMBER_WIDTH: usize = 6;

/// The diff's hunks, each line as `base head mark text`; a side without a
/// number is blank. Every prompt and tool that shows a diff to an agent uses
/// this one form, so line numbers read the same everywhere.
pub(crate) fn numbered_listing(diff: &FileDiff) -> String {
    let mut listing = String::new();
    for hunk in diff.hunks() {
        let _ = writeln!(listing, "{}", hunk.header);
        for line in &hunk.lines {
            let base = line
                .old_number
                .map(|number| number.to_string())
                .unwrap_or_default();
            let head = line
                .new_number
                .map(|number| number.to_string())
                .unwrap_or_default();
            let mark = match line.kind {
                DiffLineKind::Context => ' ',
                DiffLineKind::Added => '+',
                DiffLineKind::Removed => '-',
            };
            let _ = writeln!(
                listing,
                "{base:>LINE_NUMBER_WIDTH$} {head:>LINE_NUMBER_WIDTH$} {mark} {}",
                line.text
            );
        }
    }
    listing
}
