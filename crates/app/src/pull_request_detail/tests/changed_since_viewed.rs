use std::time::Duration;

use gpui::{AppContext as _, Entity, TestAppContext};
use qd_cache::{FileSetRevision, PullRequestListKey, ReviewScope};
use qd_github::{PullRequestFile, PullRequestRevision};

use super::cached_review::{cached_services, pull_request};
use crate::pull_request_detail::PullRequestDetail;
use crate::ui_state::UiStateRecorder;

/// The file the second version changes.
const CHANGED: &str = "src/widgets/gadget.rs";
/// The file both versions have alike.
const UNCHANGED: &str = "src/widgets/sprocket.rs";

/// A modified file at `filename` whose patch adds `added`.
fn modified(filename: &str, added: &str) -> PullRequestFile {
    PullRequestFile {
        filename: filename.into(),
        previous_filename: None,
        status: "modified".into(),
        additions: 1,
        deletions: 1,
        patch: Some(format!("@@ -1 +1 @@\n-old\n+{added}\n")),
        sha: None,
    }
}

/// The revision with head commit `head`.
fn revision(head: &str) -> FileSetRevision {
    FileSetRevision {
        commits: PullRequestRevision {
            head_sha: head.into(),
            base_sha: "base".into(),
        },
        etag: None,
    }
}

/// The index of the loaded file named `filename`.
fn file_index(detail: &PullRequestDetail, filename: &str) -> usize {
    detail
        .loaded_files()
        .iter()
        .position(|loaded| loaded.filename() == filename)
        .unwrap()
}

/// Whether `filename` shows as viewed, and as changed since viewed.
fn marks_of(
    detail: &Entity<PullRequestDetail>,
    cx: &mut TestAppContext,
    filename: &str,
) -> (bool, bool) {
    detail.update(cx, |detail, _| {
        let index = file_index(detail, filename);
        let state = detail.file_review().state_of(&detail.loaded_files()[index]);
        assert_eq!(
            detail.file_review().is_changed_since_viewed(filename),
            state.is_changed_since_viewed
        );
        (state.is_viewed, state.is_changed_since_viewed)
    })
}

/// Lets the batched viewed-mark writer save what is queued.
fn flush_marks(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

/// The saved viewed marks of pull request 1.
fn saved_marks(cx: &mut TestAppContext) -> Vec<qd_cache::ViewedFile> {
    cx.update(|app| {
        app.global::<UiStateRecorder>()
            .shared_store()
            .lock()
            .viewed_files(&ReviewScope::PullRequest(1))
            .unwrap()
    })
}

/// A review whose two files were marked viewed at version 1, then shown at
/// version 2, which changes `CHANGED`'s patch (cached as current, so no
/// client is needed).
fn review_at_second_version(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
) -> Entity<PullRequestDetail> {
    // Version 1 cached, both files marked viewed and saved.
    let services = cached_services(cx, directory);
    let cache = services.cache.clone();
    let first = pull_request(1, "t1");
    cache
        .lock()
        .replace_list(PullRequestListKey::AUTHORED, std::slice::from_ref(&first))
        .unwrap();
    cache
        .lock()
        .put_files(
            &first,
            &[modified(CHANGED, "one"), modified(UNCHANGED, "same")],
            &revision("head-1"),
        )
        .unwrap();
    let detail = cx.new(|cx| PullRequestDetail::new(services, cx));
    detail.update(cx, |detail, cx| detail.show(Some(first.clone()), None, cx));
    cx.run_until_parked();
    detail.update(cx, |detail, cx| {
        for filename in [CHANGED, UNCHANGED] {
            let index = file_index(detail, filename);
            detail.toggle_file_viewed(index, cx);
        }
    });
    flush_marks(cx);
    assert_eq!(marks_of(&detail, cx, CHANGED), (true, false));

    // Version 2 changes one file's patch.
    let second = pull_request(1, "t2");
    cache
        .lock()
        .put_files(
            &second,
            &[modified(CHANGED, "two"), modified(UNCHANGED, "same")],
            &revision("head-2"),
        )
        .unwrap();
    detail.update(cx, |detail, cx| detail.show(Some(second), None, cx));
    cx.run_until_parked();
    detail
}

/// A file viewed at one version and changed by the next is unviewed and
/// flagged, an unchanged one stays viewed; marking it viewed again clears
/// the flag, and a reload at that version keeps it cleared.
#[gpui::test]
fn a_changed_file_loses_its_mark_and_says_so(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let detail = review_at_second_version(cx, directory.path());

    // Expect: the changed file is unviewed, expanded and flagged; the other still viewed.
    detail.update(cx, |detail, _| {
        assert_eq!(detail.shown_head_sha(), Some("head-2"));
        assert_eq!(detail.file_review().viewed_count(), 1);
        let index = file_index(detail, CHANGED);
        let state = detail.file_review().state_of(&detail.loaded_files()[index]);
        assert!(!state.is_collapsed);
    });
    assert_eq!(marks_of(&detail, cx, CHANGED), (false, true));
    assert_eq!(marks_of(&detail, cx, UNCHANGED), (true, false));

    // Act: mark the changed file viewed again; the new mark replaces the outdated row.
    detail.update(cx, |detail, cx| {
        let index = file_index(detail, CHANGED);
        detail.toggle_file_viewed(index, cx);
    });
    assert_eq!(marks_of(&detail, cx, CHANGED), (true, false));
    flush_marks(cx);
    assert_eq!(saved_marks(cx).len(), 2);

    // Expect: a reload at version 2 keeps it viewed and unflagged.
    detail.update(cx, PullRequestDetail::load_changed_files);
    cx.run_until_parked();
    assert_eq!(marks_of(&detail, cx, CHANGED), (true, false));
    assert_eq!(marks_of(&detail, cx, UNCHANGED), (true, false));
}

/// Reset viewed clears the flag with the marks and deletes the outdated row,
/// so a reload flags nothing again.
#[gpui::test]
fn reset_viewed_clears_the_flag_for_good(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let detail = review_at_second_version(cx, directory.path());
    assert_eq!(marks_of(&detail, cx, CHANGED), (false, true));

    // Act: Reset viewed, and let the writer save it.
    detail.update(cx, PullRequestDetail::reset_viewed_files);
    assert_eq!(marks_of(&detail, cx, CHANGED), (false, false));
    assert_eq!(marks_of(&detail, cx, UNCHANGED), (false, false));
    flush_marks(cx);

    // Expect: no row is left, and a reload flags nothing.
    assert_eq!(saved_marks(cx).len(), 0);
    detail.update(cx, PullRequestDetail::load_changed_files);
    cx.run_until_parked();
    assert_eq!(marks_of(&detail, cx, CHANGED), (false, false));
    assert_eq!(marks_of(&detail, cx, UNCHANGED), (false, false));
}

/// Undo of a Reset brings back the viewed marks it removed, not the flag.
#[gpui::test]
fn undo_of_a_reset_restores_marks_not_the_flag(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let detail = review_at_second_version(cx, directory.path());
    detail.update(cx, |detail, cx| {
        detail.reset_viewed_files(cx);
        detail.undo_viewed_files(cx);
    });
    assert_eq!(marks_of(&detail, cx, UNCHANGED), (true, false));
    assert_eq!(marks_of(&detail, cx, CHANGED), (false, false));
}
