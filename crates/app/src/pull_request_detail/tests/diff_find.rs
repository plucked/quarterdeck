use gpui::{Entity, VisualTestContext, px};
use qd_cache::{DiffLayout, DiffViewSettings, LargeDiffs, ViewedFile};
use qd_github::PullRequestFile;

use super::cached_review::{cached_services, pull_request};
use crate::diff_view::DiffSide;
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::changed_files::ChangedFiles;
use crate::pull_request_detail::file_direction::FileDirection;
use crate::pull_request_detail::file_review_state::FileReviewState;
use crate::pull_request_detail::loaded_file::LoadedFile;
use crate::pull_request_detail::scroll_anchor::ScrollAnchor;

/// Three added files: one `Gadget` in the first, three in the second, none in the third.
fn gadget_files() -> Vec<PullRequestFile> {
    let added = |filename: &str, lines: &[&str]| PullRequestFile {
        filename: filename.into(),
        previous_filename: None,
        status: "added".into(),
        additions: u64::try_from(lines.len()).unwrap(),
        deletions: 0,
        patch: Some(format!(
            "@@ -0,0 +1,{} @@\n+{}\n",
            lines.len(),
            lines.join("\n+")
        )),
        sha: None,
    };
    vec![
        added(
            "src/widgets/alpha.rs",
            &["use crate::Gadget;", "fn alpha() {}"],
        ),
        added(
            "src/widgets/beta.rs",
            &[
                "let first = Gadget::new();",
                "let pair: (Gadget, gadget) = todo!();",
            ],
        ),
        added("src/widgets/gamma.rs", &["fn gamma() {}"]),
    ]
}

/// Opens a unified review of `files` in a window, with the files named in
/// `viewed` marked viewed (so collapsed).
fn open_review<'a>(
    files: Vec<PullRequestFile>,
    viewed: &[&str],
    cx: &'a mut gpui::TestAppContext,
) -> (Entity<PullRequestDetail>, &'a mut VisualTestContext) {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let viewed: Vec<String> = viewed.iter().map(|name| (*name).to_owned()).collect();
    cx.add_window_view(move |_, cx| {
        let mut detail = PullRequestDetail::new(services, cx);
        detail.pull_request = Some(pull_request(1, "version"));
        detail.diff_settings.layout = DiffLayout::Unified;
        let loaded: Vec<LoadedFile> = files
            .into_iter()
            .map(|file| LoadedFile::build(file, detail.diff_settings.diff_options()))
            .collect();
        let marks: Vec<ViewedFile> = loaded
            .iter()
            .filter(|file| viewed.iter().any(|name| name == file.filename()))
            .map(|file| ViewedFile {
                filename: file.filename().to_owned(),
                fingerprint: file.fingerprint,
            })
            .collect();
        detail.file_review = FileReviewState::for_loaded(&loaded, &marks, LargeDiffs::Shown);
        detail.changed_files = Some(ChangedFiles::Loaded(loaded));
        detail.rebuild_rows(ScrollAnchor::Top);
        detail
    })
}

/// Opens Find and types `query`, then lets the search finish.
fn find(detail: &Entity<PullRequestDetail>, query: &str, visual: &mut VisualTestContext) {
    visual.update(|window, app| detail.update(app, |detail, cx| detail.open_diff_find(window, cx)));
    visual.simulate_input(query);
    visual.run_until_parked();
}

/// The selected match's position, the match count and the selected match's file name.
fn selection(
    detail: &Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> (usize, usize, String) {
    visual.update(|_, app| {
        let detail = detail.read(app);
        let find = detail.diff_find.as_ref().expect("Find is open");
        let file = find.current_match().expect("a match is selected").file;
        (
            find.current + 1,
            find.matches.len(),
            detail.loaded_files()[file].filename().to_owned(),
        )
    })
}

/// Moves to the next or previous match, as Return or Shift-Return do.
fn step(
    detail: &Entity<PullRequestDetail>,
    direction: FileDirection,
    visual: &mut VisualTestContext,
) {
    visual.update(|window, app| {
        detail.update(app, |detail, cx| {
            detail.move_diff_match(direction, window, cx);
        });
    });
    visual.run_until_parked();
}

/// Moves to the next or previous match without letting background work run.
fn step_now(
    detail: &Entity<PullRequestDetail>,
    direction: FileDirection,
    visual: &mut VisualTestContext,
) {
    visual.update(|window, app| {
        detail.update(app, |detail, cx| {
            detail.move_diff_match(direction, window, cx);
        });
    });
}

/// The selected match's file, line text and first byte.
fn selected_line(
    detail: &Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> (usize, String, usize) {
    detail.update(visual, |detail, _| {
        let found = detail.diff_find.as_ref().unwrap().current_match().unwrap();
        let diff = &detail.loaded_files()[found.file].diff;
        let text = diff.hunks()[found.hunk()].lines[found.line].text.clone();
        (found.file, text, found.range.start)
    })
}

/// The selected match's hunk and line indexes in its file's diff.
fn selected_place(
    detail: &Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> (usize, usize) {
    detail.update(visual, |detail, _| {
        let found = detail.diff_find.as_ref().unwrap().current_match().unwrap();
        (found.hunk(), found.line)
    })
}

/// The last file of `gadget_files_ending_collapsed`, marked viewed there.
const LAST_FILE: &str = "src/widgets/zeta.rs";

/// `gadget_files` and a fourth file with one `Gadget`.
fn gadget_files_ending_collapsed() -> Vec<PullRequestFile> {
    let mut files = gadget_files();
    files.push(PullRequestFile {
        filename: LAST_FILE.into(),
        previous_filename: None,
        status: "added".into(),
        additions: 1,
        deletions: 0,
        patch: Some("@@ -0,0 +1 @@\n+impl Gadget {}\n".into()),
        sha: None,
    });
    files
}

/// Find counts every shown file's matches, the file label follows the
/// selection, Next crosses into the next file and wraps, and moving to
/// another file keeps the bar open.
#[gpui::test]
fn find_counts_and_walks_every_file(cx: &mut gpui::TestAppContext) {
    // The first file has one match, the second three.
    let (detail, visual) = open_review(gadget_files(), &[], cx);
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );

    // Next crosses into the second file and walks its matches.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (2, 4, "src/widgets/beta.rs".into())
    );
    step(&detail, FileDirection::Next, visual);
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (4, 4, "src/widgets/beta.rs".into())
    );

    // Past the last match it wraps to the first file; Previous wraps back.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );
    step(&detail, FileDirection::Previous, visual);
    assert_eq!(
        selection(&detail, visual),
        (4, 4, "src/widgets/beta.rs".into())
    );

    // Jumping to another file (`]`, a tree click) leaves Find open with its matches.
    detail.update(visual, |detail, cx| detail.reveal_file(2, cx));
    visual.run_until_parked();
    assert_eq!(
        selection(&detail, visual),
        (4, 4, "src/widgets/beta.rs".into())
    );
}

/// Whether file `file` is collapsed and whether it is viewed.
fn fold_of(
    detail: &Entity<PullRequestDetail>,
    file: usize,
    visual: &mut VisualTestContext,
) -> (bool, bool) {
    detail.update(visual, |detail, _| {
        let state = detail.file_review.state_of(&detail.loaded_files()[file]);
        (state.is_collapsed, state.is_viewed)
    })
}

/// Whether the selected match has a row in the shown diff.
fn selected_has_row(detail: &Entity<PullRequestDetail>, visual: &mut VisualTestContext) -> bool {
    detail.update(visual, |detail, _| {
        let find = detail.diff_find.as_ref().unwrap();
        detail.row_of_match(find.current_match().unwrap()).is_some()
    })
}

/// Typing counts and selects a match in a collapsed viewed file without
/// opening it; Return then shows that match (the file opens and stays
/// viewed) instead of skipping it, and the next Return moves on.
#[gpui::test]
fn find_expands_a_collapsed_viewed_file_to_show_its_match(cx: &mut gpui::TestAppContext) {
    const COLLAPSED: (bool, bool) = (true, true);
    const OPENED: (bool, bool) = (false, true);
    let (detail, visual) = open_review(gadget_files(), &["src/widgets/alpha.rs"], cx);
    assert_eq!(fold_of(&detail, 0, visual), COLLAPSED);

    // Typing selects the collapsed file's match and leaves the file folded.
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );
    assert_eq!(fold_of(&detail, 0, visual), COLLAPSED);
    assert!(!selected_has_row(&detail, visual));

    // Return shows that same match: the file opens, keeps its mark, and the match has a row.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );
    assert_eq!(fold_of(&detail, 0, visual), OPENED);
    assert!(selected_has_row(&detail, visual));

    // Shown once, the next Return advances.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (2, 4, "src/widgets/beta.rs".into())
    );
}

/// Refining the query moves the selection from one collapsed file to the
/// next; neither opens from typing alone.
#[gpui::test]
fn typing_never_unfolds_a_file(cx: &mut gpui::TestAppContext) {
    let added = |filename: &str, line: &str| PullRequestFile {
        filename: filename.into(),
        previous_filename: None,
        status: "added".into(),
        additions: 1,
        deletions: 0,
        patch: Some(format!("@@ -0,0 +1 @@\n+{line}\n")),
        sha: None,
    };
    let files = vec![
        added("src/widgets/alpha.rs", "fn alpha() {}"),
        added("src/widgets/beta.rs", "the z only"),
        added("src/widgets/gamma.rs", "zq here"),
    ];
    let viewed = ["src/widgets/beta.rs", "src/widgets/gamma.rs"];
    let (detail, visual) = open_review(files, &viewed, cx);

    // `z`: the first match after the reader is in the collapsed second file.
    find(&detail, "z", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 2, "src/widgets/beta.rs".into())
    );
    assert_eq!(fold_of(&detail, 1, visual), (true, true));

    // `zq`: only the third file matches; the selection moves there, and nothing opens.
    visual.simulate_input("q");
    visual.run_until_parked();
    assert_eq!(
        selection(&detail, visual),
        (1, 1, "src/widgets/gamma.rs".into())
    );
    assert_eq!(fold_of(&detail, 1, visual), (true, true));
    assert_eq!(fold_of(&detail, 2, visual), (true, true));

    // Return is what opens the selected match's file.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(fold_of(&detail, 2, visual), (false, true));
    assert_eq!(fold_of(&detail, 1, visual), (true, true));
}

/// Hide viewed while Find is open drops the hidden file's matches and
/// moves the selection to the nearest remaining one. A step taken before
/// that search lands, onto a kept match in the file that just became
/// hidden, selects it but leaves that file's fold alone.
#[gpui::test]
fn hiding_viewed_files_drops_their_matches(cx: &mut gpui::TestAppContext) {
    // Beta (three matches, shown) comes first, viewed alpha (one match) second.
    let mut files = gadget_files();
    files.swap(0, 1);
    let (detail, visual) = open_review(files, &["src/widgets/alpha.rs"], cx);
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/beta.rs".into())
    );
    assert_eq!(fold_of(&detail, 1, visual), (true, true));

    // Hide the viewed file; its search starts but has not landed.
    detail.update(visual, PullRequestDetail::toggle_hide_viewed);
    detail.update(visual, |detail, _| {
        let find = detail.diff_find.as_ref().unwrap();
        assert!(find.search.is_some(), "the rescope search is still running");
        assert_eq!(find.matches.len(), 4, "the old matches are still kept");
        assert!(detail.rows().file_start(1).is_none(), "alpha is hidden");
    });

    // Previous wraps onto alpha's kept match: selected, but its hidden file is not unfolded.
    step_now(&detail, FileDirection::Previous, visual);
    detail.update(visual, |detail, _| {
        let find = detail.diff_find.as_ref().unwrap();
        assert_eq!(find.current, 3, "the step moved onto the kept match");
        assert_eq!(find.current_match().unwrap().file, 1);
        assert!(find.search.is_some(), "still before the search landed");
    });
    assert_eq!(fold_of(&detail, 1, visual), (true, true));

    // The search lands without alpha: the selection moves to the nearest remaining match.
    visual.run_until_parked();
    assert_eq!(
        selection(&detail, visual),
        (1, 3, "src/widgets/beta.rs".into())
    );
    assert_eq!(fold_of(&detail, 1, visual), (true, true));

    // Showing viewed files again shows alpha still folded.
    detail.update(visual, PullRequestDetail::toggle_hide_viewed);
    visual.run_until_parked();
    assert_eq!(fold_of(&detail, 1, visual), (true, true));
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/beta.rs".into())
    );
}

/// Previous from the first match wraps into a collapsed last file: the
/// explicit step selects that match and opens its file to show it.
#[gpui::test]
fn previous_wraps_into_a_collapsed_last_file(cx: &mut gpui::TestAppContext) {
    let (detail, visual) = open_review(gadget_files_ending_collapsed(), &[LAST_FILE], cx);
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 5, "src/widgets/alpha.rs".into())
    );
    assert_eq!(fold_of(&detail, 3, visual), (true, true));

    step(&detail, FileDirection::Previous, visual);
    assert_eq!(selection(&detail, visual), (5, 5, LAST_FILE.into()));
    assert_eq!(fold_of(&detail, 3, visual), (false, true));
    assert!(selected_has_row(&detail, visual));
}

/// A layout switch and a whitespace rebuild while Find is open search
/// again and keep the selected match on its line, also when hiding
/// whitespace removes a line above it and moves its hunk line index.
#[gpui::test]
fn settings_changes_search_again_and_keep_the_selection(cx: &mut gpui::TestAppContext) {
    use qd_diff::WhitespaceMode;

    // A fourth file whose match sits below a whitespace-only change (and above a real one).
    let mut files = gadget_files();
    files.push(PullRequestFile {
        filename: "src/widgets/delta.rs".into(),
        previous_filename: None,
        status: "modified".into(),
        additions: 2,
        deletions: 2,
        patch: Some(
            "@@ -1,3 +1,3 @@\n-fn  spaced() {}\n+fn spaced() {}\n let first = Gadget::new();\n-old tail\n+new tail\n"
                .into(),
        ),
        sha: None,
    });
    let (detail, visual) = open_review(files, &[], cx);
    find(&detail, "gadget", visual);
    step(&detail, FileDirection::Previous, visual);
    assert_eq!(
        selection(&detail, visual),
        (5, 5, "src/widgets/delta.rs".into())
    );
    let before = selected_line(&detail, visual);
    assert_eq!(selected_place(&detail, visual), (0, 2));

    // Split rows: the matches are found again for the new layout, the selection stays.
    detail.update(visual, |detail, cx| {
        let settings = DiffViewSettings {
            layout: DiffLayout::Split,
            ..detail.diff_settings
        };
        detail.apply_diff_settings(settings, cx);
    });
    visual.run_until_parked();
    assert_eq!(
        selection(&detail, visual),
        (5, 5, "src/widgets/delta.rs".into())
    );
    assert_eq!(selected_line(&detail, visual), before);
    detail.update(visual, |detail, _| {
        let found = detail.diff_find.as_ref().unwrap().current_match().unwrap();
        assert_eq!(found.side, DiffSide::Old);
        assert!(found.mirrored, "a context line shows in both columns");
    });
    assert!(selected_has_row(&detail, visual));

    // Hiding whitespace folds the changed pair above into one line: the
    // match's line index moves up, and the selection stays on its line.
    detail.update(visual, |detail, cx| {
        let settings = DiffViewSettings {
            whitespace: WhitespaceMode::Ignore,
            ..detail.diff_settings
        };
        detail.apply_diff_settings(settings, cx);
    });
    visual.run_until_parked();
    assert_eq!(
        selection(&detail, visual),
        (5, 5, "src/widgets/delta.rs".into())
    );
    assert_eq!(selected_line(&detail, visual), before);
    assert_eq!(selected_place(&detail, visual), (0, 1));
    assert!(selected_has_row(&detail, visual));
}

/// In Guided review Find searches the step's files in authored order, and
/// another step searches that step's files.
#[gpui::test]
fn guided_steps_scope_the_search(cx: &mut gpui::TestAppContext) {
    use crate::pull_request_detail::walkthrough_bucket::WalkthroughBucket;
    use crate::pull_request_detail::walkthrough_item::WalkthroughItem;
    use crate::pull_request_detail::walkthrough_item_id::WalkthroughItemId;

    // Two steps: beta then alpha, and gamma alone (no match).
    let (detail, visual) = open_review(gadget_files(), &[], cx);
    let item = |files: Vec<usize>| WalkthroughItem {
        label: "step".into(),
        description: String::new(),
        files,
        viewed: 0,
        shown: 0,
        unviewed_shown: 0,
    };
    detail.update(visual, |detail, cx| {
        detail.walkthrough.buckets.push(WalkthroughBucket {
            order: 0,
            label: "bucket".into(),
            description: String::new(),
            files: vec![1, 0, 2],
            items: vec![item(vec![1, 0]), item(vec![2])],
            remaining: 2,
            viewed: 0,
        });
        detail.select_walkthrough_item(WalkthroughItemId { bucket: 0, item: 0 }, cx);
    });
    visual.run_until_parked();

    // The step's files only, beta's three before alpha's one.
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/beta.rs".into())
    );
    step(&detail, FileDirection::Previous, visual);
    assert_eq!(
        selection(&detail, visual),
        (4, 4, "src/widgets/alpha.rs".into())
    );

    // Another step searches its own files.
    detail.update(visual, |detail, cx| {
        detail.select_walkthrough_item(WalkthroughItemId { bucket: 0, item: 1 }, cx);
    });
    visual.run_until_parked();
    detail.update(visual, |detail, _| {
        let find = detail.diff_find.as_ref().expect("Find stays open");
        assert!(find.matches.is_empty());
        assert!(find.search.is_none());
    });
}

/// In a guided step, a member folded by hand keeps its fold while typing
/// selects its match; Return unfolds it once to show the match, and the
/// next Return moves on without folding it again.
#[gpui::test]
fn guided_return_unfolds_a_folded_member_once(cx: &mut gpui::TestAppContext) {
    use crate::pull_request_detail::walkthrough_bucket::WalkthroughBucket;
    use crate::pull_request_detail::walkthrough_item::WalkthroughItem;
    use crate::pull_request_detail::walkthrough_item_id::WalkthroughItemId;

    // One step of alpha then beta, with alpha folded from its header.
    let (detail, visual) = open_review(gadget_files(), &[], cx);
    detail.update(visual, |detail, cx| {
        detail.walkthrough.buckets.push(WalkthroughBucket {
            order: 0,
            label: "bucket".into(),
            description: String::new(),
            files: vec![0, 1],
            items: vec![WalkthroughItem {
                label: "step".into(),
                description: String::new(),
                files: vec![0, 1],
                viewed: 0,
                shown: 0,
                unviewed_shown: 0,
            }],
            remaining: 1,
            viewed: 0,
        });
        detail.select_walkthrough_item(WalkthroughItemId { bucket: 0, item: 0 }, cx);
        detail.toggle_group_file(0, cx);
    });
    visual.run_until_parked();
    let is_alpha_open = |visual: &mut VisualTestContext| {
        detail.update(visual, |detail, _| {
            detail.walkthrough.group_diff.expanded.contains(&0)
        })
    };
    assert!(!is_alpha_open(visual));

    // Typing selects alpha's match and leaves the member folded.
    find(&detail, "gadget", visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );
    assert!(!is_alpha_open(visual));
    assert!(!selected_has_row(&detail, visual));

    // Return unfolds the member and shows the same match.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (1, 4, "src/widgets/alpha.rs".into())
    );
    assert!(is_alpha_open(visual));
    assert!(selected_has_row(&detail, visual));

    // Return again advances into beta; alpha stays open.
    step(&detail, FileDirection::Next, visual);
    assert_eq!(
        selection(&detail, visual),
        (2, 4, "src/widgets/beta.rs".into())
    );
    assert!(is_alpha_open(visual));
}

/// Switching to another view tab closes Find./// Switching to another view tab closes Find.
#[gpui::test]
fn another_tab_closes_find(cx: &mut gpui::TestAppContext) {
    use crate::pull_request_detail::detail_mode::DetailMode;

    let (detail, visual) = open_review(gadget_files(), &[], cx);
    find(&detail, "gadget", visual);
    detail.update(visual, |detail, cx| {
        detail.set_detail_mode(DetailMode::Summary, cx);
        assert!(detail.diff_find.is_none());
    });
}

/// Navigating a file's matches clears the sticky header even after a very tall wrapped row.
#[gpui::test]
fn diff_find_reveals_matches_after_wrapped_rows(cx: &mut gpui::TestAppContext) {
    use qd_cache::LineWrapping;

    // Place two occurrences after a line taller than the whole viewport.
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let file = PullRequestFile {
        filename: "a.txt".into(),
        previous_filename: None,
        status: "added".into(),
        additions: 103,
        deletions: 0,
        patch: Some(format!(
            "@@ -0,0 +1,103 @@\n+{}\n+first hit\n+second hit\n{}",
            "tall ".repeat(3000),
            "+tail\n".repeat(100)
        )),
        sha: None,
    };
    let (pane, visual) = cx.add_window_view(|_, cx| {
        let mut detail = PullRequestDetail::new(services, cx);
        detail.pull_request = Some(pull_request(1, "version"));
        detail.diff_settings.layout = DiffLayout::Unified;
        detail.diff_settings.wrapping = LineWrapping::Wrap;
        detail.changed_files = Some(ChangedFiles::Loaded(vec![LoadedFile::build(
            file,
            detail.diff_settings.diff_options(),
        )]));
        detail.rebuild_rows(ScrollAnchor::Top);
        detail
    });
    visual.update(|window, app| pane.update(app, |detail, cx| detail.open_diff_find(window, cx)));
    visual.simulate_input("hit");
    visual.run_until_parked();

    // Check the actual drawn row after forward navigation and a wrap back from the first result.
    let check_visible = |expected: usize, visual: &mut gpui::VisualTestContext| {
        visual.update(|_, app| {
            let detail = pane.read(app);
            let find = detail.diff_find.as_ref().unwrap();
            assert_eq!(find.current, expected);
            assert_eq!(find.matches.len(), 2);
            let row = detail.row_of_match(find.current_match().unwrap()).unwrap();
            let viewport = detail.list().viewport_bounds();
            let bounds = detail.list().bounds_for_item(row).unwrap();
            assert!(
                bounds.top() >= viewport.top() + px(38.),
                "{bounds:?} in {viewport:?}"
            );
            assert!(
                bounds.bottom() <= viewport.bottom(),
                "{bounds:?} in {viewport:?}"
            );
        });
    };
    check_visible(0, visual);
    visual.update(|window, app| {
        pane.update(app, |detail, cx| {
            detail.move_diff_match(FileDirection::Previous, window, cx);
        });
    });
    visual.run_until_parked();
    check_visible(1, visual);
}

/// The native keymap opens the diff search field from queue focus and Escape returns to the diff.
#[gpui::test]
fn find_shortcut_focuses_and_dismisses_the_search_field(cx: &mut gpui::TestAppContext) {
    use crate::app_commands::install_app_commands;
    use crate::app_update::AppUpdater;
    use crate::review_queue::ReviewQueue;
    use qd_cache::{FileSetRevision, PullRequestListKey};
    use qd_github::PullRequestRevision;

    // Open a queue with one cached patch and leave keyboard focus on the queue.
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let pull_request = pull_request(1, "version");
    let file = PullRequestFile {
        filename: "a.rs".into(),
        previous_filename: None,
        status: "added".into(),
        additions: 2,
        deletions: 0,
        patch: Some("@@ -0,0 +1,2 @@\n+value\n+value".into()),
        sha: None,
    };
    let revision = FileSetRevision {
        commits: PullRequestRevision {
            head_sha: "head".into(),
            base_sha: "base".into(),
        },
        etag: None,
    };
    {
        let mut cache = services.cache.lock();
        cache
            .replace_list(
                PullRequestListKey::AUTHORED,
                std::slice::from_ref(&pull_request),
            )
            .unwrap();
        cache.put_files(&pull_request, &[file], &revision).unwrap();
    }
    cx.update(|app| {
        install_app_commands(app);
        AppUpdater::start(app);
    });
    let window = cx.add_window(|window, cx| ReviewQueue::new(services, window, cx));
    cx.run_until_parked();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    let find_focused = |visual: &mut gpui::VisualTestContext| {
        visual.update(|window, _| {
            window
                .context_stack()
                .iter()
                .any(|context| context.contains("DiffFind"))
        })
    };

    // Single-letter review shortcuts must type into Find, and Shift-Return must stay in the field.
    visual.simulate_keystrokes("cmd-f");
    assert!(find_focused(&mut visual));
    visual.simulate_keystrokes("v a l u e");
    visual.simulate_keystrokes("enter shift-enter");
    assert!(find_focused(&mut visual));

    // Reopening Find selects the query for replacement.
    visual.simulate_keystrokes("cmd-f cmd-c");
    let copied = cx.read(|app| app.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("value"));
    visual.simulate_keystrokes("escape");
    assert!(!find_focused(&mut visual));
}

#[gpui::test]
fn active_file_outline_tracks_current_diff_target(cx: &mut gpui::TestAppContext) {
    let (detail, visual) = open_review(gadget_files(), &[], cx);
    visual.run_until_parked();

    assert!(visual.debug_bounds("active-file-header-0").is_some());
    assert!(visual.debug_bounds("active-file-header-1").is_none());

    detail.update(visual, PullRequestDetail::reveal_next_file);
    visual.run_until_parked();

    assert!(visual.debug_bounds("active-file-header-0").is_none());
    assert!(visual.debug_bounds("active-file-header-1").is_some());

    detail.update(visual, PullRequestDetail::reveal_previous_file);
    visual.run_until_parked();
    assert!(visual.debug_bounds("active-file-header-0").is_some());

    // Marking the active file viewed advances the outline to the next unviewed file.
    detail.update(visual, |detail, cx| {
        detail.viewed_scope = Some(qd_cache::ReviewScope::PullRequest(1));
        detail.mark_current_viewed_and_advance(cx);
    });
    visual.run_until_parked();

    assert!(visual.debug_bounds("active-file-header-0").is_none());
    assert!(visual.debug_bounds("active-file-header-1").is_some());
}
