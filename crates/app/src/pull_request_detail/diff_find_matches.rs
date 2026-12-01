use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use qd_cache::DiffLayout;
use qd_diff::{DiffLine, FileDiff};
use qd_github::LineSide;
use regex::{Regex, RegexBuilder};

use super::diff_find_order::DiffFindOrder;
use super::diff_find_place::DiffFindPlace;
use super::diff_find_scope::DiffFindScope;
use crate::diff_view::DiffSide;

/// Occurrences kept at most, so a one-letter query in a huge pull request
/// cannot hold millions of them; past it the count says it is partial
/// (`N of 100000+`) rather than dropping matches silently.
pub(super) const MAX_DIFF_FIND_MATCHES: usize = 100_000;

/// One occurrence in the shown diff. It names its file, hunk and line, not
/// a row, so rows rebuilt meanwhile never make it point elsewhere; the row
/// is looked up when it is drawn or navigated to. Mirrored split context
/// belongs to both columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiffFindMatch {
    pub file: usize,
    /// The file's place in the searched order.
    file_position: usize,
    /// The line's index in its hunk.
    pub line: usize,
    pub order: DiffFindOrder,
    pub side: DiffSide,
    pub range: Range<usize>,
    pub mirrored: bool,
    /// Which line of the file it is on, by number, for keeping it selected
    /// across a search of a rebuilt diff.
    identity: MatchIdentity,
}

impl DiffFindMatch {
    pub fn hunk(&self) -> usize {
        self.order.hunk
    }
}

/// An occurrence named by what stays when the diff is rebuilt or shown in
/// another layout: its line's number on one side (the new file's when the
/// line has one, so context and added lines use it in both layouts; else the
/// old file's) and its first byte. Hunk and line indexes do not stay: a
/// layout switch, revealed context or a whitespace change moves them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MatchIdentity {
    side: LineSide,
    number: u32,
    start: usize,
}

impl MatchIdentity {
    /// The identity of an occurrence starting at byte `start` of `line`.
    fn of(line: &DiffLine, start: usize) -> Self {
        let (side, number) = match (line.new_number, line.old_number) {
            (Some(number), _) => (LineSide::New, number),
            (None, Some(number)) => (LineSide::Old, number),
            (None, None) => (LineSide::Old, 0),
        };
        Self {
            side,
            number,
            start,
        }
    }
}

/// One line of a file's diff, for finding its occurrences when drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LineKey {
    file: usize,
    hunk: usize,
    line: usize,
}

/// A line being scanned, with where its occurrences go.
struct ScannedLine {
    file: usize,
    file_position: usize,
    hunk: usize,
    line: usize,
    /// Its row in the hunk (`DiffFindOrder::row`).
    row: usize,
    side: DiffSide,
    mirrored: bool,
}

/// Literal, case-insensitive occurrences in the displayed code of every
/// file of a `DiffFindScope`, ordered by file (the scope's order), then
/// hunk, row, column and byte. A file counts what it shows expanded, also
/// while collapsed: its changed and context lines, revealed context
/// included, hidden gaps not; a split context line once.
#[derive(Default)]
pub(super) struct DiffFindMatches {
    occurrences: Vec<DiffFindMatch>,
    /// Each line's occurrences, as a range of `occurrences`.
    by_line: HashMap<LineKey, Range<usize>>,
    /// Each occurrence by file and identity, for keeping a selection.
    by_identity: HashMap<(usize, MatchIdentity), usize>,
    /// The searched files' places in the order, by file index.
    positions: HashMap<usize, usize>,
    scope: DiffFindScope,
    /// `MAX_DIFF_FIND_MATCHES` was reached and later occurrences are not kept.
    is_partial: bool,
}

impl DiffFindMatches {
    /// Scans every file of `scope` for `query`; `None` when `is_cancelled`
    /// turns true (checked between files), so a superseded scan stops early.
    pub fn search(scope: DiffFindScope, query: &str, is_cancelled: &AtomicBool) -> Option<Self> {
        let mut matches = Self {
            positions: scope
                .files()
                .iter()
                .enumerate()
                .map(|(position, scoped)| (scoped.file, position))
                .collect(),
            ..Self::default()
        };
        let pattern = RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
            .ok()
            .filter(|_| !query.is_empty());
        if let Some(pattern) = pattern {
            for (position, scoped) in scope.files().iter().enumerate() {
                if is_cancelled.load(Ordering::Relaxed) {
                    return None;
                }
                matches.scan_file(
                    &pattern,
                    scope.layout(),
                    scoped.file,
                    position,
                    &scoped.diff,
                );
                if matches.is_partial {
                    break;
                }
            }
        }
        matches.scope = scope;
        Some(matches)
    }

    /// Scans one file's lines in the order `layout` shows them.
    fn scan_file(
        &mut self,
        pattern: &Regex,
        layout: DiffLayout,
        file: usize,
        file_position: usize,
        diff: &FileDiff,
    ) {
        for (hunk_index, hunk) in diff.hunks().iter().enumerate() {
            let line_of = |line: usize, row: usize, side: DiffSide, mirrored: bool| ScannedLine {
                file,
                file_position,
                hunk: hunk_index,
                line,
                row,
                side,
                mirrored,
            };
            match layout {
                DiffLayout::Unified => {
                    for (line, text) in hunk.lines.iter().enumerate() {
                        self.scan_line(
                            pattern,
                            text,
                            &line_of(line, line, DiffSide::Unified, false),
                        );
                    }
                }
                DiffLayout::Split => {
                    // A split context line has one source location even though both columns show it.
                    for pair in hunk.split_rows() {
                        let row = pair.old.or(pair.new).unwrap_or(0);
                        if let Some(old) = pair.old {
                            let mirrored = pair.old == pair.new;
                            self.scan_line(
                                pattern,
                                &hunk.lines[old],
                                &line_of(old, row, DiffSide::Old, mirrored),
                            );
                        }
                        if let Some(new) = pair.new
                            && pair.old != pair.new
                        {
                            self.scan_line(
                                pattern,
                                &hunk.lines[new],
                                &line_of(new, row, DiffSide::New, false),
                            );
                        }
                    }
                }
            }
            if self.is_partial {
                return;
            }
        }
    }

    /// Records the occurrences in one line's text, up to the bound.
    fn scan_line(&mut self, pattern: &Regex, line: &DiffLine, scanned: &ScannedLine) {
        let first = self.occurrences.len();
        let column = usize::from(scanned.side == DiffSide::New);
        for found in pattern.find_iter(&line.text) {
            if self.occurrences.len() == MAX_DIFF_FIND_MATCHES {
                self.is_partial = true;
                break;
            }
            let identity = MatchIdentity::of(line, found.start());
            self.by_identity
                .insert((scanned.file, identity), self.occurrences.len());
            self.occurrences.push(DiffFindMatch {
                file: scanned.file,
                file_position: scanned.file_position,
                line: scanned.line,
                order: DiffFindOrder {
                    hunk: scanned.hunk,
                    row: scanned.row,
                    column,
                    start: found.start(),
                },
                side: scanned.side,
                range: found.range(),
                mirrored: scanned.mirrored,
                identity,
            });
        }
        if self.occurrences.len() > first {
            let key = LineKey {
                file: scanned.file,
                hunk: scanned.hunk,
                line: scanned.line,
            };
            self.by_line.insert(key, first..self.occurrences.len());
        }
    }

    pub fn len(&self) -> usize {
        self.occurrences.len()
    }

    pub fn is_empty(&self) -> bool {
        self.occurrences.is_empty()
    }

    /// Whether later occurrences were left out at `MAX_DIFF_FIND_MATCHES`.
    pub fn is_partial(&self) -> bool {
        self.is_partial
    }

    pub fn get(&self, index: usize) -> Option<&DiffFindMatch> {
        self.occurrences.get(index)
    }

    /// Whether file `file`'s matches were found in `diff` shown in
    /// `layout`, as the diff shows now: a file rebuilt since (whitespace,
    /// revealed context) or another layout has none until the search runs
    /// again, so no stale byte range is drawn or navigated to.
    pub fn were_found_in(&self, file: usize, diff: &Arc<FileDiff>, layout: DiffLayout) -> bool {
        self.scope.layout() == layout
            && self
                .positions
                .get(&file)
                .and_then(|position| self.scope.files().get(*position))
                .is_some_and(|scoped| Arc::ptr_eq(&scoped.diff, diff))
    }

    /// The occurrences on line `line` of hunk `hunk` of file `file`, with
    /// their positions in the navigation order.
    pub fn on_line(
        &self,
        file: usize,
        hunk: usize,
        line: usize,
    ) -> impl Iterator<Item = (usize, &DiffFindMatch)> {
        let range = self
            .by_line
            .get(&LineKey { file, hunk, line })
            .cloned()
            .unwrap_or_default();
        let first = range.start;
        self.occurrences[range]
            .iter()
            .enumerate()
            .map(move |(offset, found)| (first + offset, found))
    }

    /// The first occurrence at or after `place`, wrapping to the first when
    /// none follows it (or `place` is not in the searched files); 0 when
    /// there are none.
    pub fn first_at_or_after(&self, place: Option<&DiffFindPlace>) -> usize {
        let Some(place) = place else {
            return 0;
        };
        let Some(position) = self.positions.get(&place.file).copied() else {
            return 0;
        };
        let index =
            self.occurrences
                .partition_point(|found| match found.file_position.cmp(&position) {
                    std::cmp::Ordering::Less => true,
                    std::cmp::Ordering::Equal => place.within.is_after(found.order),
                    std::cmp::Ordering::Greater => false,
                });
        match index.cmp(&self.occurrences.len()) {
            std::cmp::Ordering::Less => index,
            std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => 0,
        }
    }

    /// The occurrence of `previous` (an earlier search for the same query)
    /// at `current` if these matches have one on the same line (by number
    /// and side) at the same byte, else the next one of `previous` they
    /// have (wrapping): the selection stays put, or moves to the nearest
    /// following match that remains. `None` when none remains.
    pub fn kept_selection(&self, previous: &DiffFindMatches, current: usize) -> Option<usize> {
        let count = previous.len();
        (0..count)
            .filter_map(|step| previous.get((current + step) % count))
            .find_map(|old| self.by_identity.get(&(old.file, old.identity)).copied())
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::{DiffOptions, WhitespaceMode};

    use super::*;
    use crate::pull_request_detail::place_in_file::PlaceInFile;
    use crate::pull_request_detail::scoped_file::ScopedFile;

    /// A file built from `patch`.
    fn diff(patch: &str) -> Arc<FileDiff> {
        Arc::new(FileDiff::build(patch, DiffOptions::default()))
    }

    /// Searches `files` (index, diff) in that order.
    fn search(
        layout: DiffLayout,
        files: &[(usize, &Arc<FileDiff>)],
        query: &str,
    ) -> DiffFindMatches {
        let scope = DiffFindScope::new(
            layout,
            files
                .iter()
                .map(|(file, diff)| ScopedFile {
                    file: *file,
                    diff: (*diff).clone(),
                })
                .collect(),
        );
        DiffFindMatches::search(scope, query, &AtomicBool::new(false)).unwrap()
    }

    /// The (file, line) of every occurrence, in navigation order.
    fn stops(matches: &DiffFindMatches) -> Vec<(usize, usize)> {
        (0..matches.len())
            .filter_map(|index| matches.get(index))
            .map(|found| (found.file, found.line))
            .collect()
    }

    /// Metacharacters match literally and Unicode case folding returns original byte ranges.
    #[test]
    fn finds_repeated_literals_in_unified_code() {
        let file = diff("@@ -1 +1 @@\n-old\n+π.É.é\n");
        let found = search(DiffLayout::Unified, &[(1, &file)], ".é");
        assert_eq!(
            found
                .on_line(1, 0, 1)
                .map(|(_, found)| found.range.clone())
                .collect::<Vec<_>>(),
            [2..5, 5..8]
        );
        assert!(found.on_line(1, 0, 0).next().is_none());
        assert_eq!(search(DiffLayout::Unified, &[(1, &file)], "").len(), 0);
    }

    /// Split context counts once per file and each changed side is visited in row order.
    #[test]
    fn split_context_has_one_stop_and_both_changed_sides_match() {
        let file = diff("@@ -1,2 +1,2 @@\n hit context\n-hit old\n+hit new\n");
        let other = diff("@@ -1,2 +1,2 @@\n hit again\n-x\n+y\n");
        let found = search(DiffLayout::Split, &[(0, &file), (1, &other)], "HIT");
        assert_eq!(stops(&found), [(0, 0), (0, 1), (0, 2), (1, 0)]);
        let first = found.get(0).unwrap();
        assert!(first.mirrored);
        assert_eq!(found.get(1).unwrap().side, DiffSide::Old);
        assert_eq!(found.get(2).unwrap().side, DiffSide::New);
        assert!(found.get(3).unwrap().mirrored);
    }

    /// Files follow the scope's order (a guided step's, not index order),
    /// and files outside the scope (hidden ones) are not searched.
    #[test]
    fn orders_by_the_scope_and_leaves_out_hidden_files() {
        let one = diff("@@ -0,0 +1 @@\n+widget\n");
        let two = diff("@@ -0,0 +1,2 @@\n+widget\n+widget widget\n");
        let hidden = diff("@@ -0,0 +1 @@\n+widget\n");
        let found = search(DiffLayout::Unified, &[(5, &two), (2, &one)], "widget");
        assert_eq!(stops(&found), [(5, 0), (5, 1), (5, 1), (2, 0)]);
        assert!(found.were_found_in(5, &two, DiffLayout::Unified));
        assert!(!found.were_found_in(5, &two, DiffLayout::Split));
        assert!(!found.were_found_in(7, &hidden, DiffLayout::Unified));
        let rebuilt = diff("@@ -0,0 +1 @@\n+widget\n");
        assert!(!found.were_found_in(5, &rebuilt, DiffLayout::Unified));
    }

    /// Opening starts at the reader's place, moves on to the next file when
    /// the current one has nothing after it, and wraps after the last.
    #[test]
    fn starts_at_or_after_the_reader_and_wraps() {
        let one = diff("@@ -0,0 +1,3 @@\n+gadget\n+other\n+gadget\n");
        let two = diff("@@ -0,0 +1 @@\n+gadget\n");
        let empty = diff("@@ -0,0 +1 @@\n+nothing\n");
        let found = search(
            DiffLayout::Unified,
            &[(0, &one), (1, &empty), (2, &two)],
            "gadget",
        );
        let at = |file, within| found.first_at_or_after(Some(&DiffFindPlace { file, within }));
        assert_eq!(found.first_at_or_after(None), 0);
        assert_eq!(at(0, PlaceInFile::Start), 0);
        assert_eq!(at(0, PlaceInFile::At(DiffFindOrder::row_start(0, 1))), 1);
        assert_eq!(at(0, PlaceInFile::End), 2);
        assert_eq!(at(1, PlaceInFile::Start), 2);
        assert_eq!(at(2, PlaceInFile::End), 0);
        assert_eq!(at(9, PlaceInFile::Start), 0);
    }

    /// A rescope keeps the selected match, or moves to the nearest following
    /// one that remains when its file was hidden.
    #[test]
    fn keeps_the_selection_or_the_next_remaining_match() {
        let one = diff("@@ -0,0 +1,2 @@\n+gadget\n+gadget\n");
        let two = diff("@@ -0,0 +1 @@\n+gadget\n");
        let before = search(DiffLayout::Unified, &[(0, &one), (1, &two)], "gadget");
        let same = search(DiffLayout::Unified, &[(0, &one), (1, &two)], "gadget");
        assert_eq!(same.kept_selection(&before, 1), Some(1));
        let without_first = search(DiffLayout::Unified, &[(1, &two)], "gadget");
        assert_eq!(without_first.kept_selection(&before, 1), Some(0));
        let nothing = search(DiffLayout::Unified, &[], "gadget");
        assert_eq!(nothing.kept_selection(&before, 1), None);
    }

    /// The selected match's (side, number, start) after a search of `after`.
    fn kept_line(
        after: &DiffFindMatches,
        before: &DiffFindMatches,
        current: usize,
    ) -> (LineSide, u32, usize) {
        let kept = after.kept_selection(before, current).unwrap();
        let identity = after.get(kept).unwrap().identity;
        (identity.side, identity.number, identity.start)
    }

    /// A match on an added line stays selected through Unified → Split →
    /// Unified, although its hunk row and column differ between layouts.
    #[test]
    fn keeps_the_line_across_layouts() {
        let file = diff("@@ -1,3 +1,3 @@\n gadget here\n-old gadget\n+new gadget\n");
        let unified = search(DiffLayout::Unified, &[(0, &file)], "gadget");
        let added = 2;
        assert_eq!(unified.get(added).unwrap().side, DiffSide::Unified);
        let split = search(DiffLayout::Split, &[(0, &file)], "gadget");
        let in_split = split.kept_selection(&unified, added).unwrap();
        assert_ne!(
            split.get(in_split).unwrap().order,
            unified.get(added).unwrap().order
        );
        assert_eq!(split.get(in_split).unwrap().side, DiffSide::New);
        assert_eq!(kept_line(&split, &unified, added), (LineSide::New, 2, 4));
        let back = search(DiffLayout::Unified, &[(0, &file)], "gadget");
        assert_eq!(back.kept_selection(&split, in_split), Some(added));
    }

    /// Revealing context above a hunk shifts its line indexes, not its line
    /// numbers: the selected match stays on its line.
    #[test]
    fn keeps_the_line_when_context_is_revealed_above() {
        let shown = diff("@@ -3,1 +3,1 @@\n-old gadget\n+new gadget\n");
        let revealed = diff("@@ -1,3 +1,3 @@\n first\n second\n-old gadget\n+new gadget\n");
        let before = search(DiffLayout::Unified, &[(0, &shown)], "gadget");
        let after = search(DiffLayout::Unified, &[(0, &revealed)], "gadget");
        let kept = after.kept_selection(&before, 1).unwrap();
        assert_eq!(after.get(kept).unwrap().line, 3);
        assert_eq!(kept_line(&after, &before, 1), (LineSide::New, 3, 4));
    }

    /// A whitespace change that removes the selected match's line moves the
    /// selection to the next match that remains.
    #[test]
    fn moves_on_when_whitespace_folding_removes_the_line() {
        let patch = "@@ -1,2 +1,2 @@\n-gadget  one\n-gadget two\n+gadget one\n+gadget three\n";
        let shown = diff(patch);
        let folded = Arc::new(FileDiff::build(
            patch,
            DiffOptions {
                whitespace: WhitespaceMode::Ignore,
                ..DiffOptions::default()
            },
        ));
        let before = search(DiffLayout::Unified, &[(0, &shown)], "gadget");
        assert_eq!(kept_line(&before, &before, 0), (LineSide::Old, 1, 0));
        let after = search(DiffLayout::Unified, &[(0, &folded)], "gadget");
        assert_eq!(kept_line(&after, &before, 0), (LineSide::Old, 2, 0));
    }

    /// Past the bound the occurrences stop and the result says it is partial.
    #[test]
    fn says_when_the_bound_cut_it_short() {
        let crowded = diff(&format!(
            "@@ -0,0 +1 @@\n+{}\n",
            "a".repeat(MAX_DIFF_FIND_MATCHES + 1)
        ));
        let found = search(DiffLayout::Unified, &[(0, &crowded)], "a");
        assert_eq!(found.len(), MAX_DIFF_FIND_MATCHES);
        assert!(found.is_partial());
        assert!(!search(DiffLayout::Unified, &[(0, &crowded)], "b").is_partial());
    }

    /// A cancelled scan returns nothing to apply.
    #[test]
    fn a_cancelled_scan_returns_nothing() {
        let one = diff("@@ -0,0 +1 @@\n+gadget\n");
        let scope =
            DiffFindScope::new(DiffLayout::Unified, vec![ScopedFile { file: 0, diff: one }]);
        assert!(DiffFindMatches::search(scope, "gadget", &AtomicBool::new(true)).is_none());
    }
}
