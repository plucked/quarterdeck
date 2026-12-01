use std::collections::{HashMap, HashSet};

use qd_cache::{LargeDiffs, PatchFingerprint, ViewedFile};

use super::diff_size::DiffSize;
use super::loaded_file::LoadedFile;
use super::viewed_toggle::ViewedToggle;
use crate::diff_view::FileDiffState;

/// How a file starts when it loads, and why: the one decision for every
/// file's first fold, whose variants name each case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartingFold {
    /// Shown with its lines.
    Expanded,
    /// Folded because the user marked it viewed at this patch.
    FoldedViewed,
    /// Folded because its diff is very large, whatever the setting says.
    FoldedVeryLarge,
    /// Folded because its diff is large and Large diffs is Collapse.
    FoldedBySetting,
}

impl StartingFold {
    /// How a file of `size` starts: a viewed file folds; an unviewed one
    /// folds when very large, or when large and `large_diffs` folds them.
    fn decide(size: DiffSize, is_viewed: bool, large_diffs: LargeDiffs) -> Self {
        if is_viewed {
            return Self::FoldedViewed;
        }
        match (size, large_diffs) {
            (DiffSize::Huge, _) => Self::FoldedVeryLarge,
            (DiffSize::Large, LargeDiffs::Collapsed) => Self::FoldedBySetting,
            (DiffSize::Large, LargeDiffs::Shown) | (DiffSize::Small, _) => Self::Expanded,
        }
    }
}

/// Which of the selected pull request's files are viewed, which changed
/// since they were marked viewed, and which are collapsed, by file name.
/// How each starts is `StartingFold::decide`'s: viewed and very large files
/// fold, large ones when the Large diffs setting says so.
#[derive(Debug, Default)]
pub struct FileReviewState {
    viewed: HashSet<String>,
    collapsed: HashSet<String>,
    /// The files with a saved viewed mark made for another patch: they
    /// changed since the user viewed them, so they are not viewed (as on
    /// GitHub) and say so. A file leaves it when marked viewed again; a load
    /// starts afresh from the saved marks.
    changed_since_viewed: HashSet<String>,
    /// The collapsed files the Large diffs setting folded (at load or on a
    /// change to Collapse) and the user has not touched since, so a change
    /// to Show unfolds exactly these. A file leaves it when the user folds
    /// or unfolds it by hand or marks it viewed; a new load starts afresh.
    folded_by_setting: HashSet<String>,
}

impl FileReviewState {
    /// The state for freshly loaded `files`: a saved mark counts only when
    /// its fingerprint matches the file's current patch (one for another
    /// patch flags the file as changed since viewed, unless its fingerprint
    /// is revision-scoped: then a new revision alone changed it, and the
    /// file is only unviewed), and each file starts as
    /// `StartingFold::decide` says for `large_diffs`.
    pub fn for_loaded(
        files: &[LoadedFile],
        viewed_marks: &[ViewedFile],
        large_diffs: LargeDiffs,
    ) -> Self {
        // The marks by file name, so matching stays linear for 17k files.
        let marks: HashMap<&str, PatchFingerprint> = viewed_marks
            .iter()
            .map(|mark| (mark.filename.as_str(), mark.fingerprint))
            .collect();
        let mut state = Self::default();
        for loaded in files {
            let filename = loaded.filename();
            // A mark for this patch is viewed; one for another patch is outdated.
            let is_viewed = match marks.get(filename) {
                Some(fingerprint) if *fingerprint == loaded.fingerprint => {
                    state.viewed.insert(filename.to_owned());
                    true
                }
                // A pure rename or mode change read from a whole diff: its mark
                // cannot tell whether the file changed, so it claims nothing.
                Some(_) if PatchFingerprint::is_revision_scoped(&loaded.file) => false,
                Some(_) => {
                    state.changed_since_viewed.insert(filename.to_owned());
                    false
                }
                None => false,
            };
            // Fold as decided, remembering the folds that are the setting's.
            match StartingFold::decide(loaded.diff_size(), is_viewed, large_diffs) {
                StartingFold::Expanded => {}
                StartingFold::FoldedViewed | StartingFold::FoldedVeryLarge => {
                    state.collapsed.insert(filename.to_owned());
                }
                StartingFold::FoldedBySetting => {
                    state.collapsed.insert(filename.to_owned());
                    state.folded_by_setting.insert(filename.to_owned());
                }
            }
        }
        state
    }

    /// How `file` shows.
    pub fn state_of(&self, file: &LoadedFile) -> FileDiffState {
        FileDiffState {
            is_collapsed: self.collapsed.contains(file.filename()),
            is_viewed: self.viewed.contains(file.filename()),
            is_changed_since_viewed: self.changed_since_viewed.contains(file.filename()),
        }
    }

    pub fn viewed_count(&self) -> usize {
        self.viewed.len()
    }

    pub fn is_viewed(&self, filename: &str) -> bool {
        self.viewed.contains(filename)
    }

    /// Whether the file was marked viewed at another patch: it changed since.
    pub fn is_changed_since_viewed(&self, filename: &str) -> bool {
        self.changed_since_viewed.contains(filename)
    }

    /// Marks `file` viewed (collapsing it) or not viewed (expanding it), for
    /// a folder's checkbox; `None` when it already was.
    pub fn set_viewed(&mut self, file: &LoadedFile, is_viewed: bool) -> Option<ViewedToggle> {
        (self.is_viewed(file.filename()) != is_viewed).then(|| self.toggle_viewed(file))
    }

    /// Collapses an expanded file or expands a collapsed one, by hand: the
    /// Large diffs setting no longer owns its fold.
    pub fn toggle_collapsed(&mut self, filename: &str) {
        self.folded_by_setting.remove(filename);
        if !self.collapsed.remove(filename) {
            self.collapsed.insert(filename.to_owned());
        }
    }

    /// Drops `file`'s outdated mark (Reset viewed, or a bulk unmark): the
    /// file is no longer flagged as changed since viewed, and the returned
    /// unmark deletes the outdated row locally. `None` when it had none.
    /// Not a viewed change: it goes neither to GitHub nor into Undo.
    pub fn forget_outdated_mark(&mut self, file: &LoadedFile) -> Option<ViewedToggle> {
        let filename = file.filename();
        self.changed_since_viewed
            .remove(filename)
            .then(|| ViewedToggle::Unmarked(filename.to_owned()))
    }

    /// Marks `file` viewed (collapsing it; a new mark replaces an outdated
    /// one) or unmarks it (expanding it, unless it is very large: only an
    /// explicit expand of that file opens one, so it keeps its fold and
    /// shows its note).
    pub fn toggle_viewed(&mut self, file: &LoadedFile) -> ViewedToggle {
        let filename = file.filename().to_owned();
        self.folded_by_setting.remove(&filename);
        if self.viewed.remove(&filename) {
            if !keeps_fold_when_unmarked(file) {
                self.collapsed.remove(&filename);
            }
            ViewedToggle::Unmarked(filename)
        } else {
            self.changed_since_viewed.remove(&filename);
            self.viewed.insert(filename.clone());
            self.collapsed.insert(filename.clone());
            ViewedToggle::Marked(ViewedFile {
                filename,
                fingerprint: file.fingerprint,
            })
        }
    }

    /// Collapses every file by hand.
    pub fn collapse_all(&mut self, files: &[LoadedFile]) {
        self.folded_by_setting.clear();
        self.collapsed = files
            .iter()
            .map(|loaded| loaded.filename().to_owned())
            .collect();
    }

    /// Expands every file by hand.
    pub fn expand_all(&mut self) {
        self.folded_by_setting.clear();
        self.collapsed.clear();
    }

    /// Follows a change of the Large diffs setting to `large_diffs`; returns
    /// whether any file folded or unfolded. Show unfolds the files the
    /// setting folded and the user left alone, unless one has grown very
    /// large since (showing whitespace again); Collapse folds the expanded
    /// unviewed files `StartingFold::decide` folds for the setting, and
    /// remembers them. Viewed, very large and hand-folded files keep their
    /// fold either way.
    pub fn refold_large_diffs(&mut self, files: &[LoadedFile], large_diffs: LargeDiffs) -> bool {
        match large_diffs {
            LargeDiffs::Shown => {
                // Each of the setting's folds is decided again at the file's
                // current size; all of them leave the set.
                let mut is_changed = false;
                for loaded in files {
                    let filename = loaded.filename();
                    if !self.folded_by_setting.remove(filename) {
                        continue;
                    }
                    let fold = StartingFold::decide(
                        loaded.diff_size(),
                        self.viewed.contains(filename),
                        large_diffs,
                    );
                    if fold == StartingFold::Expanded {
                        is_changed |= self.collapsed.remove(filename);
                    }
                }
                self.folded_by_setting.clear();
                is_changed
            }
            LargeDiffs::Collapsed => {
                let mut is_changed = false;
                for loaded in files {
                    let filename = loaded.filename();
                    if self.collapsed.contains(filename) {
                        continue;
                    }
                    let fold = StartingFold::decide(
                        loaded.diff_size(),
                        self.viewed.contains(filename),
                        large_diffs,
                    );
                    if fold == StartingFold::FoldedBySetting {
                        self.collapsed.insert(filename.to_owned());
                        self.folded_by_setting.insert(filename.to_owned());
                        is_changed = true;
                    }
                }
                is_changed
            }
        }
    }
}

/// Whether unmarking `file` leaves its fold as it is: a very large file
/// opens only on an explicit expand, so the starting decision for it as an
/// unviewed file says whether to keep it. The setting never decides a very
/// large file, so either choice of it gives the same answer.
fn keeps_fold_when_unmarked(file: &LoadedFile) -> bool {
    StartingFold::decide(file.diff_size(), false, LargeDiffs::Shown)
        == StartingFold::FoldedVeryLarge
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::PullRequestFile;

    use super::*;

    fn loaded(filename: &str, patch: &str) -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: filename.into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 1,
                deletions: 1,
                patch: Some(patch.into()),
                sha: None,
            },
            DiffOptions::default(),
        )
    }

    /// Reset unmarks all viewed files once and preserves unrelated folding.
    #[test]
    fn reset_viewed_clears_marks_and_preserves_unviewed_folds() {
        let files = [
            loaded("src/a.rs", "@@ -1 +1 @@\n-a\n+b\n"),
            loaded("tests/a.rs", "@@ -1 +1 @@\n-c\n+d\n"),
            loaded("generated/a.rs", "@@ -1 +1 @@\n-e\n+f\n"),
        ];
        let mut state = FileReviewState::default();
        state.set_viewed(&files[0], true);
        state.set_viewed(&files[1], true);
        state.toggle_collapsed(files[2].filename());

        assert_eq!(
            files
                .iter()
                .filter_map(|file| state.set_viewed(file, false))
                .collect::<Vec<_>>(),
            vec![
                ViewedToggle::Unmarked("src/a.rs".into()),
                ViewedToggle::Unmarked("tests/a.rs".into()),
            ]
        );
        assert_eq!(state.viewed_count(), 0);
        assert!(!state.state_of(&files[0]).is_collapsed);
        assert!(!state.state_of(&files[1]).is_collapsed);
        assert!(state.state_of(&files[2]).is_collapsed);
        assert_eq!(
            files
                .iter()
                .filter_map(|file| state.set_viewed(file, false))
                .collect::<Vec<_>>(),
            []
        );
    }

    /// A saved mark holds only while the patch is the one it was made for.
    #[test]
    fn viewed_mark_needs_matching_fingerprint() {
        let unchanged = loaded("a.rs", "@@ -1 +1 @@\n-a\n+b\n");
        let changed = loaded("b.rs", "@@ -1 +1 @@\n-c\n+e\n");
        let marks = [
            ViewedFile {
                filename: "a.rs".into(),
                fingerprint: unchanged.fingerprint,
            },
            ViewedFile {
                filename: "b.rs".into(),
                fingerprint: loaded("b.rs", "@@ -1 +1 @@\n-c\n+d\n").fingerprint,
            },
        ];
        let state = FileReviewState::for_loaded(
            &[unchanged.clone(), changed.clone()],
            &marks,
            LargeDiffs::Shown,
        );
        assert!(state.state_of(&unchanged).is_viewed);
        assert!(state.state_of(&unchanged).is_collapsed);
        assert!(!state.state_of(&changed).is_viewed);
    }

    /// A mark made for another patch flags the file as changed since viewed,
    /// unviewed and expanded; a matching mark or none flags nothing.
    #[test]
    fn outdated_mark_flags_the_file_changed_since_viewed() {
        let unchanged = loaded("a.rs", "@@ -1 +1 @@\n-a\n+b\n");
        let changed = loaded("b.rs", "@@ -1 +1 @@\n-c\n+e\n");
        let unmarked = loaded("c.rs", "@@ -1 +1 @@\n-f\n+g\n");
        let marks = [
            ViewedFile {
                filename: "a.rs".into(),
                fingerprint: unchanged.fingerprint,
            },
            ViewedFile {
                filename: "b.rs".into(),
                fingerprint: loaded("b.rs", "@@ -1 +1 @@\n-c\n+d\n").fingerprint,
            },
        ];
        let files = [unchanged.clone(), changed.clone(), unmarked.clone()];
        let state = FileReviewState::for_loaded(&files, &marks, LargeDiffs::Shown);

        assert!(!state.is_changed_since_viewed("a.rs"));
        assert!(state.is_changed_since_viewed("b.rs"));
        assert!(!state.is_changed_since_viewed("c.rs"));
        let changed_state = state.state_of(&changed);
        assert!(changed_state.is_changed_since_viewed);
        assert!(!changed_state.is_viewed);
        assert!(!changed_state.is_collapsed);
        assert_eq!(state.viewed_count(), 1);
    }

    /// A file whose fingerprint includes the revision (no patch, no blob
    /// SHA) is unviewed by a new revision but not claimed to have changed.
    #[test]
    fn a_revision_scoped_mark_is_not_flagged() {
        let at = |head: &str| qd_github::PullRequestRevision {
            head_sha: head.into(),
            base_sha: "base".into(),
        };
        let renamed = PullRequestFile {
            filename: "src/new.rs".into(),
            previous_filename: Some("src/old.rs".into()),
            status: "renamed".into(),
            additions: 0,
            deletions: 0,
            patch: None,
            sha: None,
        };
        let before =
            LoadedFile::at_revision(renamed.clone(), DiffOptions::default(), Some(&at("one")));
        let after = LoadedFile::at_revision(renamed, DiffOptions::default(), Some(&at("two")));
        let mark = ViewedFile {
            filename: "src/new.rs".into(),
            fingerprint: before.fingerprint,
        };
        let state = FileReviewState::for_loaded(
            std::slice::from_ref(&after),
            std::slice::from_ref(&mark),
            LargeDiffs::Shown,
        );
        assert!(!state.state_of(&after).is_viewed);
        assert!(!state.is_changed_since_viewed("src/new.rs"));
    }

    /// Forgetting an outdated mark clears the flag once and unmarks the
    /// file's row; a file without one gives nothing.
    #[test]
    fn forgetting_an_outdated_mark_clears_the_flag() {
        let changed = loaded("b.rs", "@@ -1 +1 @@\n-c\n+e\n");
        let plain = loaded("c.rs", "@@ -1 +1 @@\n-f\n+g\n");
        let outdated = ViewedFile {
            filename: "b.rs".into(),
            fingerprint: loaded("b.rs", "@@ -1 +1 @@\n-c\n+d\n").fingerprint,
        };
        let mut state = FileReviewState::for_loaded(
            &[changed.clone(), plain.clone()],
            std::slice::from_ref(&outdated),
            LargeDiffs::Shown,
        );
        assert_eq!(
            state.forget_outdated_mark(&changed),
            Some(ViewedToggle::Unmarked("b.rs".into()))
        );
        assert!(!state.is_changed_since_viewed("b.rs"));
        assert_eq!(state.forget_outdated_mark(&changed), None);
        assert_eq!(state.forget_outdated_mark(&plain), None);
    }

    /// Marking a changed file viewed again clears its flag; unmarking it
    /// afterwards does not bring the flag back, nor does a load whose marks
    /// match.
    #[test]
    fn marking_viewed_again_clears_the_flag() {
        let changed = loaded("b.rs", "@@ -1 +1 @@\n-c\n+e\n");
        let outdated = ViewedFile {
            filename: "b.rs".into(),
            fingerprint: loaded("b.rs", "@@ -1 +1 @@\n-c\n+d\n").fingerprint,
        };
        let mut state = FileReviewState::for_loaded(
            std::slice::from_ref(&changed),
            std::slice::from_ref(&outdated),
            LargeDiffs::Shown,
        );
        assert!(state.is_changed_since_viewed("b.rs"));

        // Marked viewed: the new mark replaces the outdated one.
        let ViewedToggle::Marked(mark) = state.toggle_viewed(&changed) else {
            panic!("expected a new mark");
        };
        assert!(!state.is_changed_since_viewed("b.rs"));
        assert!(state.state_of(&changed).is_viewed);

        // Unmarked again: not viewed, and not flagged either.
        state.toggle_viewed(&changed);
        assert!(!state.is_changed_since_viewed("b.rs"));

        // A load with the new mark: viewed, not flagged.
        let reloaded =
            FileReviewState::for_loaded(std::slice::from_ref(&changed), &[mark], LargeDiffs::Shown);
        assert!(reloaded.state_of(&changed).is_viewed);
        assert!(!reloaded.is_changed_since_viewed("b.rs"));
    }

    /// Marking viewed collapses the file; unmarking expands it again.
    #[test]
    fn toggling_viewed_collapses_and_expands() {
        let file = loaded("a.rs", "@@ -1 +1 @@\n-a\n+b\n");
        let mut state =
            FileReviewState::for_loaded(std::slice::from_ref(&file), &[], LargeDiffs::Shown);

        let marked = state.toggle_viewed(&file);
        assert!(matches!(marked, ViewedToggle::Marked(ref mark) if mark.filename == "a.rs"));
        assert!(state.state_of(&file).is_collapsed);

        assert_eq!(
            state.toggle_viewed(&file),
            ViewedToggle::Unmarked("a.rs".into())
        );
        assert!(!state.state_of(&file).is_collapsed);
        assert_eq!(state.viewed_count(), 0);
    }

    /// A modified file of `changed_lines` changed lines: half removed, half
    /// added, of which the first `whitespace_only` pairs differ only in
    /// indentation.
    fn sized_file(filename: &str, changed_lines: usize, whitespace_only: usize) -> LoadedFile {
        use std::fmt::Write as _;

        let pairs = changed_lines / 2;
        let mut patch = format!("@@ -1,{pairs} +1,{pairs} @@\n");
        for line in 0..pairs {
            writeln!(patch, "-value_{line}").unwrap();
        }
        for line in 0..pairs {
            match line.cmp(&whitespace_only) {
                std::cmp::Ordering::Less => writeln!(patch, "+    value_{line}").unwrap(),
                std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => {
                    writeln!(patch, "+changed_{line}").unwrap();
                }
            }
        }
        loaded(filename, &patch)
    }

    fn large_file(filename: &str) -> LoadedFile {
        sized_file(filename, 500, 0)
    }

    fn huge_file(filename: &str) -> LoadedFile {
        sized_file(filename, 21_000, 0)
    }

    fn small_file(filename: &str) -> LoadedFile {
        loaded(filename, "@@ -1 +1 @@\n-a\n+b\n")
    }

    /// Viewed files always start folded and very large ones always too;
    /// large ones only when the setting collapses them; small unviewed ones never.
    #[test]
    fn starting_fold_names_each_case() {
        assert_eq!(large_file("big.json").diff_size(), DiffSize::Large);
        assert_eq!(huge_file("huge.json").diff_size(), DiffSize::Huge);
        assert_eq!(small_file("a.rs").diff_size(), DiffSize::Small);
        let decide = StartingFold::decide;

        // Unviewed: a very large file always folds, a large one under Collapse only.
        for large_diffs in [LargeDiffs::Shown, LargeDiffs::Collapsed] {
            assert_eq!(
                decide(DiffSize::Huge, false, large_diffs),
                StartingFold::FoldedVeryLarge
            );
            assert_eq!(
                decide(DiffSize::Small, false, large_diffs),
                StartingFold::Expanded
            );
        }
        assert_eq!(
            decide(DiffSize::Large, false, LargeDiffs::Shown),
            StartingFold::Expanded
        );
        assert_eq!(
            decide(DiffSize::Large, false, LargeDiffs::Collapsed),
            StartingFold::FoldedBySetting
        );

        // Viewed: every file folds as viewed, whatever its size and the setting.
        for size in [DiffSize::Small, DiffSize::Large, DiffSize::Huge] {
            for large_diffs in [LargeDiffs::Shown, LargeDiffs::Collapsed] {
                assert_eq!(decide(size, true, large_diffs), StartingFold::FoldedViewed);
            }
        }
    }

    /// Loading follows the decision: large files show by default and start
    /// folded under Collapse, very large ones start folded under both;
    /// collapse all and expand all cover every file.
    #[test]
    fn files_start_as_the_setting_and_their_size_say() {
        let large = large_file("big.json");
        let huge = huge_file("huge.json");
        let small = small_file("a.rs");
        let files = [large.clone(), huge.clone(), small.clone()];
        let shown = FileReviewState::for_loaded(&files, &[], LargeDiffs::Shown);
        assert!(!shown.state_of(&large).is_collapsed);
        assert!(shown.state_of(&huge).is_collapsed);

        let mut state = FileReviewState::for_loaded(&files, &[], LargeDiffs::Collapsed);
        assert!(state.state_of(&large).is_collapsed);
        assert!(state.state_of(&huge).is_collapsed);
        assert!(!state.state_of(&small).is_collapsed);

        state.collapse_all(&files);
        assert!(state.state_of(&small).is_collapsed);
        state.expand_all();
        assert!(!state.state_of(&large).is_collapsed);
    }

    /// Show unfolds only what the setting folded: a viewed large file, a
    /// very large file and a small file folded by hand keep their fold.
    #[test]
    fn refolding_touches_only_the_settings_folds() {
        // Set up under Show: a large file, a viewed large one, a very large
        // one and a small file folded by hand.
        let large = large_file("big.json");
        let viewed = large_file("seen.json");
        let huge = huge_file("huge.json");
        let small = small_file("a.rs");
        let files = [large.clone(), viewed.clone(), huge.clone(), small.clone()];
        let mut state = FileReviewState::for_loaded(&files, &[], LargeDiffs::Shown);
        state.set_viewed(&viewed, true);
        state.toggle_collapsed(small.filename());

        // Collapse folds the large file only; asking again changes nothing.
        assert!(state.refold_large_diffs(&files, LargeDiffs::Collapsed));
        assert!(state.state_of(&large).is_collapsed);
        assert!(!state.refold_large_diffs(&files, LargeDiffs::Collapsed));

        // Show unfolds it again; the others stay folded.
        assert!(state.refold_large_diffs(&files, LargeDiffs::Shown));
        assert!(!state.state_of(&large).is_collapsed);
        assert!(state.state_of(&viewed).is_collapsed);
        assert!(state.state_of(&huge).is_collapsed);
        assert!(state.state_of(&small).is_collapsed);
        assert!(!state.refold_large_diffs(&files, LargeDiffs::Shown));
    }

    /// A file the setting folded unfolds on Show even after hiding
    /// whitespace made it small, so the fold is never stuck.
    #[test]
    fn a_settings_fold_unfolds_after_the_file_shrank() {
        // Set up under Collapse: 450 changed lines, 100 of them whitespace-only.
        let file = sized_file("table.rs", 450, 50);
        assert_eq!(file.diff_size(), DiffSize::Large);
        let mut state =
            FileReviewState::for_loaded(std::slice::from_ref(&file), &[], LargeDiffs::Collapsed);
        assert!(state.state_of(&file).is_collapsed);

        // Hide whitespace: 350 changed lines, small, still folded.
        let shrunk = file.rebuilt(DiffOptions {
            whitespace: qd_diff::WhitespaceMode::Ignore,
            ..DiffOptions::default()
        });
        assert_eq!(shrunk.diff.changed_line_count(), 350);
        assert_eq!(shrunk.diff_size(), DiffSize::Small);
        assert!(state.state_of(&shrunk).is_collapsed);

        // Show unfolds it.
        assert!(state.refold_large_diffs(std::slice::from_ref(&shrunk), LargeDiffs::Shown));
        assert!(!state.state_of(&shrunk).is_collapsed);
    }

    /// A large file folded by hand under Show stays folded through
    /// Collapse → Show; one expanded by hand under Collapse stays expanded
    /// until the setting changes.
    #[test]
    fn hand_folds_of_large_files_survive_the_setting() {
        let folded = large_file("folded.json");
        let opened = large_file("opened.json");
        let files = [folded.clone(), opened.clone()];

        // Folded by hand under Show: Collapse and Show leave it folded.
        let mut state = FileReviewState::for_loaded(&files, &[], LargeDiffs::Shown);
        state.toggle_collapsed(folded.filename());
        state.refold_large_diffs(&files, LargeDiffs::Collapsed);
        state.refold_large_diffs(&files, LargeDiffs::Shown);
        assert!(state.state_of(&folded).is_collapsed);
        assert!(!state.state_of(&opened).is_collapsed);

        // Expanded by hand under Collapse: it stays expanded, and a later
        // Show has nothing of the setting's to unfold for it.
        let mut state = FileReviewState::for_loaded(&files, &[], LargeDiffs::Collapsed);
        state.toggle_collapsed(opened.filename());
        assert!(!state.state_of(&opened).is_collapsed);
        state.refold_large_diffs(&files, LargeDiffs::Shown);
        assert!(!state.state_of(&opened).is_collapsed);
        assert!(!state.state_of(&folded).is_collapsed);
    }

    /// Unmarking a viewed very large file, alone or in bulk, keeps it
    /// folded; a merely large one expands as before.
    #[test]
    fn unmarking_keeps_a_very_large_file_folded() {
        let huge = huge_file("huge.json");
        let large = large_file("big.json");
        let files = [huge.clone(), large.clone()];
        let mut state = FileReviewState::for_loaded(&files, &[], LargeDiffs::Shown);
        for file in &files {
            state.set_viewed(file, true);
        }

        // Its own Viewed box: still folded; the large file opens.
        state.toggle_viewed(&huge);
        state.toggle_viewed(&large);
        assert!(state.state_of(&huge).is_collapsed);
        assert!(!state.state_of(&large).is_collapsed);

        // A bulk unmark (Reset viewed, a folder, a bucket): the same.
        for file in &files {
            state.set_viewed(file, true);
        }
        for file in &files {
            state.set_viewed(file, false);
        }
        assert!(state.state_of(&huge).is_collapsed);
        assert!(!state.state_of(&huge).is_viewed);
        assert!(!state.state_of(&large).is_collapsed);
    }

    /// A file the setting folded while large stays folded on Show once it
    /// has grown very large (whitespace shown again), and leaves the set.
    #[test]
    fn show_keeps_a_settings_fold_that_grew_very_large() {
        // Set up under Collapse with whitespace hidden: 21,000 changed
        // lines, all but 1,000 of them whitespace-only, so large.
        let shown_whitespace = sized_file("gen.rs", 21_000, 10_000);
        let hidden_whitespace = shown_whitespace.rebuilt(DiffOptions {
            whitespace: qd_diff::WhitespaceMode::Ignore,
            ..DiffOptions::default()
        });
        assert_eq!(hidden_whitespace.diff_size(), DiffSize::Large);
        assert_eq!(shown_whitespace.diff_size(), DiffSize::Huge);
        let mut state = FileReviewState::for_loaded(
            std::slice::from_ref(&hidden_whitespace),
            &[],
            LargeDiffs::Collapsed,
        );
        assert!(state.state_of(&hidden_whitespace).is_collapsed);

        // Whitespace shown again, then Show: very large now, so it stays folded.
        let files = std::slice::from_ref(&shown_whitespace);
        assert!(!state.refold_large_diffs(files, LargeDiffs::Shown));
        assert!(state.state_of(&shown_whitespace).is_collapsed);

        // It left the set: hiding whitespace again and choosing Show changes nothing.
        let files = std::slice::from_ref(&hidden_whitespace);
        assert!(!state.refold_large_diffs(files, LargeDiffs::Shown));
        assert!(state.state_of(&hidden_whitespace).is_collapsed);
    }
}
