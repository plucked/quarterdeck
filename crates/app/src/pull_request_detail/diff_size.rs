/// Changed lines above which a file's diff counts as large: Settings → File
/// Diff → Large diffs → Collapse starts such files folded. A reading
/// preference: folding them saves no noticeable work.
pub const LARGE_DIFF_LINES: usize = 400;

/// Changed lines above which a file's diff counts as very large and always
/// starts folded, whatever the Large diffs setting says: only real
/// monsters (a lockfile, vendored or generated code). Every diff is built
/// either way, but an expanded file adds a row per line, and every full row
/// rebuild (a fold, a filter, a setting, a load) walks all rows to build
/// them, reset the list and estimate their heights: ~0.27 µs per row in a
/// dev build, so 5k lines ≈ 1.4 ms, 20k ≈ 5 ms, 100k ≈ 27 ms (a dropped
/// frame), against three rows folded. Only an explicit expand of the file
/// (its header, its note, a jump into it) opens one; unmarking it viewed or
/// a Large diffs change keeps it folded. The size is checked when files
/// load and when a fold is decided again (an unmark, a Large diffs change),
/// not on a whitespace change: a file that grows past this while expanded
/// stays expanded.
pub const HUGE_DIFF_LINES: usize = 20_000;

/// How big a file's shown diff is, by its changed lines (added plus
/// removed), which hiding whitespace changes can lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffSize {
    /// At most [`LARGE_DIFF_LINES`].
    Small,
    /// Over [`LARGE_DIFF_LINES`], at most [`HUGE_DIFF_LINES`].
    Large,
    /// Over [`HUGE_DIFF_LINES`].
    Huge,
}

impl DiffSize {
    /// The size of a diff with `changed_lines` added and removed lines.
    pub fn of(changed_lines: usize) -> Self {
        if changed_lines > HUGE_DIFF_LINES {
            Self::Huge
        } else if changed_lines > LARGE_DIFF_LINES {
            Self::Large
        } else {
            Self::Small
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each threshold is the last line count of the smaller size.
    #[test]
    fn sizes_change_just_past_each_threshold() {
        assert_eq!(DiffSize::of(LARGE_DIFF_LINES), DiffSize::Small);
        assert_eq!(DiffSize::of(LARGE_DIFF_LINES + 1), DiffSize::Large);
        assert_eq!(DiffSize::of(HUGE_DIFF_LINES), DiffSize::Large);
        assert_eq!(DiffSize::of(HUGE_DIFF_LINES + 1), DiffSize::Huge);
    }
}
