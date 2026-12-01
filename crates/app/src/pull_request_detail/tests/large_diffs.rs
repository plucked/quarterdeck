use gpui::{AppContext as _, Entity, TestAppContext};
use qd_cache::{DiffLayout, DiffViewSettings, FileSetRevision, LargeDiffs, PullRequestListKey};
use qd_github::{PullRequestFile, PullRequestRevision};

use super::cached_review::{cached_services, pull_request};
use crate::app_settings::AppSettings;
use crate::diff_view::FileNote;
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::detail_row::DetailRow;

/// Lines of the deleted file: over the 400-line threshold.
const LARGE_FILE_LINES: usize = 424;

/// Lines of the added generated file: over the 20,000-line threshold.
const HUGE_FILE_LINES: usize = 21_000;

/// A deleted file of `LARGE_FILE_LINES` lines, a small modified one and an
/// added file of `HUGE_FILE_LINES` lines.
fn changed_files() -> [PullRequestFile; 3] {
    let removed_lines = "-gone\n".repeat(LARGE_FILE_LINES);
    let added_lines = "+row\n".repeat(HUGE_FILE_LINES);
    [
        PullRequestFile {
            filename: "src/widgets/legacy.rs".into(),
            previous_filename: None,
            status: "removed".into(),
            additions: 0,
            deletions: u64::try_from(LARGE_FILE_LINES).unwrap(),
            patch: Some(format!("@@ -1,{LARGE_FILE_LINES} +0,0 @@\n{removed_lines}")),
            sha: None,
        },
        PullRequestFile {
            filename: "src/widgets/gadget.rs".into(),
            previous_filename: None,
            status: "modified".into(),
            additions: 1,
            deletions: 1,
            patch: Some("@@ -1 +1 @@\n-old\n+new\n".into()),
            sha: None,
        },
        PullRequestFile {
            filename: "src/widgets/generated.rs".into(),
            previous_filename: None,
            status: "added".into(),
            additions: u64::try_from(HUGE_FILE_LINES).unwrap(),
            deletions: 0,
            patch: Some(format!("@@ -0,0 +1,{HUGE_FILE_LINES} @@\n{added_lines}")),
            sha: None,
        },
    ]
}

/// The index of the loaded file named `filename`.
fn file_index(detail: &PullRequestDetail, filename: &str) -> usize {
    detail
        .loaded_files()
        .iter()
        .position(|loaded| loaded.filename() == filename)
        .unwrap()
}

/// Whether the file named `filename` is collapsed, and the rows it shows.
fn shown_file(
    detail: &Entity<PullRequestDetail>,
    filename: &str,
    cx: &mut TestAppContext,
) -> (bool, Vec<DetailRow>) {
    detail.update(cx, |detail, _| {
        let file = file_index(detail, filename);
        let state = detail.file_review.state_of(&detail.loaded_files()[file]);
        let range = detail.rows().file_range(file).unwrap();
        (state.is_collapsed, detail.rows().rows_in(range).to_vec())
    })
}

/// Changes Settings → File Diff with `change`, keeping the other choices.
fn change_diff_settings(change: impl FnOnce(&mut DiffViewSettings), cx: &mut TestAppContext) {
    cx.update(|app| {
        let mut settings = AppSettings::diff_view(app);
        change(&mut settings);
        AppSettings::set_diff_view(app, settings);
    });
    cx.run_until_parked();
}

/// Chooses `large_diffs` in Settings → File Diff, keeping the other choices.
fn choose_large_diffs(large_diffs: LargeDiffs, cx: &mut TestAppContext) {
    change_diff_settings(|settings| settings.large_diffs = large_diffs, cx);
}

/// Opens an offline cached review of `changed_files`, its database in `directory`.
fn open_review(directory: &std::path::Path, cx: &mut TestAppContext) -> Entity<PullRequestDetail> {
    let services = cached_services(cx, directory);
    let pull_request = pull_request(1, "version");
    let revision = FileSetRevision {
        commits: PullRequestRevision {
            head_sha: "head".into(),
            base_sha: "base".into(),
        },
        etag: None,
    };
    services
        .cache
        .lock()
        .replace_list(
            PullRequestListKey::AUTHORED,
            std::slice::from_ref(&pull_request),
        )
        .unwrap();
    services
        .cache
        .lock()
        .put_files(&pull_request, &changed_files(), &revision)
        .unwrap();
    let detail = cx.new(|cx| PullRequestDetail::new(services, cx));
    detail.update(cx, |detail, cx| detail.show(Some(pull_request), None, cx));
    cx.run_until_parked();
    detail
}

/// A large unviewed file shows after load by default; choosing Collapse folds
/// it with the click-to-show note and Show unfolds it, while a small file the
/// user folded by hand and a very large file stay folded throughout, and a
/// large file expanded by hand under Collapse stays expanded through an
/// unrelated settings change.
#[gpui::test]
fn large_diffs_setting_folds_and_unfolds_the_open_review(cx: &mut TestAppContext) {
    // Set up: an offline cached review of a large, a small and a very large file.
    let directory = tempfile::tempdir().unwrap();
    let detail = open_review(directory.path(), cx);
    let [large, small, huge] = changed_files().map(|file| file.filename);

    // Expect the default: the large file shows its lines, without the note.
    assert_eq!(
        cx.update(|app| AppSettings::diff_view(app).large_diffs),
        LargeDiffs::Shown
    );
    let (is_collapsed, rows) = shown_file(&detail, &large, cx);
    assert!(!is_collapsed);
    assert!(rows.len() > LARGE_FILE_LINES);
    assert!(
        !rows
            .iter()
            .any(|row| matches!(row, DetailRow::FileNote { .. }))
    );

    // Expect the very large file folded anyway, with its own note.
    let (is_collapsed, rows) = shown_file(&detail, &huge, cx);
    assert!(is_collapsed);
    assert!(rows.contains(&DetailRow::FileNote {
        file: detail.update(cx, |detail, _| file_index(detail, &huge)),
        note: FileNote::CollapsedVeryLarge {
            changed_lines: HUGE_FILE_LINES
        },
    }));

    // Fold the small file by hand, then choose Collapse: the large file folds.
    detail.update(cx, |detail, cx| {
        let file = file_index(detail, &small);
        detail.toggle_file_collapsed(file, cx);
    });
    choose_large_diffs(LargeDiffs::Collapsed, cx);
    let (is_collapsed, rows) = shown_file(&detail, &large, cx);
    assert!(is_collapsed);
    let large_file = detail.update(cx, |detail, _| file_index(detail, &large));
    assert_eq!(
        rows,
        [
            DetailRow::FileHeader { file: large_file },
            DetailRow::FileNote {
                file: large_file,
                note: FileNote::CollapsedLarge {
                    changed_lines: LARGE_FILE_LINES
                },
            },
            DetailRow::FileEnd { file: large_file },
        ]
    );
    assert!(shown_file(&detail, &small, cx).0);

    // Choose Show again: the large file unfolds, the small and very large ones stay folded.
    choose_large_diffs(LargeDiffs::Shown, cx);
    let (is_collapsed, rows) = shown_file(&detail, &large, cx);
    assert!(!is_collapsed);
    assert!(rows.len() > LARGE_FILE_LINES);
    assert!(shown_file(&detail, &small, cx).0);
    assert!(shown_file(&detail, &huge, cx).0);

    // Under Collapse, expand the large file by hand, then change the layout:
    // it stays expanded.
    choose_large_diffs(LargeDiffs::Collapsed, cx);
    assert!(shown_file(&detail, &large, cx).0);
    detail.update(cx, |detail, cx| {
        let file = file_index(detail, &large);
        detail.toggle_file_collapsed(file, cx);
    });
    change_diff_settings(|settings| settings.layout = DiffLayout::Split, cx);
    assert!(!shown_file(&detail, &large, cx).0);
}

/// Whether the file named `filename` is viewed.
fn is_viewed(detail: &Entity<PullRequestDetail>, filename: &str, cx: &mut TestAppContext) -> bool {
    detail.update(cx, |detail, _| {
        let file = file_index(detail, filename);
        detail
            .file_review
            .state_of(&detail.loaded_files()[file])
            .is_viewed
    })
}

/// Expects the very large file folded and unviewed, offering to show itself.
fn expect_very_large_folded(
    detail: &Entity<PullRequestDetail>,
    filename: &str,
    cx: &mut TestAppContext,
) {
    let (is_collapsed, rows) = shown_file(detail, filename, cx);
    assert!(is_collapsed);
    assert!(!is_viewed(detail, filename, cx));
    let file = detail.update(cx, |detail, _| file_index(detail, filename));
    assert!(rows.contains(&DetailRow::FileNote {
        file,
        note: FileNote::CollapsedVeryLarge {
            changed_lines: HUGE_FILE_LINES
        },
    }));
}

/// Unmarking a viewed very large file keeps it folded with its note, on its
/// own Viewed box, in bulk and through Undo; a large file still expands.
#[gpui::test]
fn unmarking_keeps_a_very_large_file_folded(cx: &mut TestAppContext) {
    // Set up: the review of a large, a small and a very large file.
    let directory = tempfile::tempdir().unwrap();
    let detail = open_review(directory.path(), cx);
    let [large, _, huge] = changed_files().map(|file| file.filename);
    let [large_file, huge_file] = detail.update(cx, |detail, _| {
        [&large, &huge].map(|name| file_index(detail, name))
    });

    // Its own Viewed box, marked then unmarked.
    detail.update(cx, |detail, cx| detail.toggle_file_viewed(huge_file, cx));
    assert!(is_viewed(&detail, &huge, cx));
    detail.update(cx, |detail, cx| detail.toggle_file_viewed(huge_file, cx));
    expect_very_large_folded(&detail, &huge, cx);

    // A bulk mark and unmark: the very large file stays folded, the large one opens.
    let both = [large_file, huge_file];
    detail.update(cx, |detail, cx| detail.set_files_viewed(&both, true, cx));
    detail.update(cx, |detail, cx| detail.set_files_viewed(&both, false, cx));
    expect_very_large_folded(&detail, &huge, cx);
    assert!(!shown_file(&detail, &large, cx).0);

    // Undo of a bulk mark: unviewed again, still folded.
    detail.update(cx, |detail, cx| {
        detail.set_files_viewed(&[huge_file], true, cx);
    });
    detail.update(cx, PullRequestDetail::undo_viewed_files);
    expect_very_large_folded(&detail, &huge, cx);
    cx.run_until_parked();
}
