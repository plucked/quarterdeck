use std::time::Duration;

use gpui::{AppContext as _, Entity, TestAppContext};
use qd_cache::{FileSetRevision, PullRequestListKey};
use qd_github::{PullRequestFile, PullRequestRevision};
use qd_studio::{ClaudeModel, PromptFilterMatch};

use super::cached_review::{cached_services, pull_request};
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::candidate_file::CandidateFile;
use crate::pull_request_detail::instruction_check::InstructionCheck;
use crate::pull_request_detail::open_drawer::OpenDrawer;
use crate::pull_request_detail::prompt_filter_result::PromptFilterResult;
use crate::pull_request_detail::prompt_filter_start::PromptFilterStart;

/// The instruction every scenario here types.
const INSTRUCTION: &str = "Hide all files that only rename things";

/// A file the run matched, unviewed when the result arrives.
const RENAMED: &str = "src/widgets/gadget.rs";
/// A file the run matched that the reviewer marks viewed before applying.
const FORMATTED: &str = "src/widgets/lever.rs";
/// A file the run did not match.
const KEPT: &str = "src/widgets/sprocket.rs";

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

/// Whether `filename` is viewed, and whether the diff shows it.
fn shown_state(
    detail: &Entity<PullRequestDetail>,
    cx: &mut TestAppContext,
    filename: &str,
) -> (bool, bool) {
    detail.update(cx, |detail, _| {
        let index = file_index(detail, filename);
        (
            detail.file_review().is_viewed(filename),
            detail.rows().file_start(index).is_some(),
        )
    })
}

/// Pull request 1 at `head` with three files, cached as current, shown in a
/// new detail (no client is needed).
fn shown_review(cx: &mut TestAppContext, directory: &std::path::Path) -> Entity<PullRequestDetail> {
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
            &[
                modified(RENAMED, "renamed"),
                modified(FORMATTED, "formatted"),
                modified(KEPT, "logic"),
            ],
            &revision("head-1"),
        )
        .unwrap();
    let detail = cx.new(|cx| PullRequestDetail::new(services, cx));
    detail.update(cx, |detail, cx| detail.show(Some(first), None, cx));
    cx.run_until_parked();
    detail
}

/// Puts a finished result on the detail, as a run over every unviewed file
/// that matched `RENAMED` and `FORMATTED` would leave it.
fn finish_with_matches(detail: &Entity<PullRequestDetail>, cx: &mut TestAppContext) {
    detail.update(cx, |detail, cx| {
        let candidates = CandidateFile::unviewed(detail.loaded_files(), |filename| {
            detail.file_review().is_viewed(filename)
        });
        let matches = [RENAMED, FORMATTED]
            .into_iter()
            .map(|path| PromptFilterMatch {
                path: path.into(),
                reason: "Only renames and reformats; the logic stays.".into(),
            })
            .collect();
        detail.prompt_filter.result = Some(PromptFilterResult::new(
            detail.prompt_filter_snapshot().unwrap(),
            &candidates,
            matches,
            ClaudeModel::Haiku,
            Some(0.02),
        ));
        detail.refresh_prompt_filter_markable();
        cx.notify();
    });
}

/// Opens the prompt filter drawer, types the instruction and picks Opus,
/// as a reviewer does before a run.
fn open_with_instruction(detail: &Entity<PullRequestDetail>, cx: &mut TestAppContext) {
    detail.update(cx, |detail, cx| {
        detail.focus_drawer.open = OpenDrawer::PromptFilter;
        detail.focus_drawer.prompt_input.update(cx, |input, cx| {
            input.set_text(INSTRUCTION, cx);
        });
        detail.set_prompt_filter_model(ClaudeModel::Opus, cx);
    });
    cx.run_until_parked();
    detail.update(cx, |detail, _| {
        assert_eq!(detail.prompt_filter.instruction, InstructionCheck::Fits);
    });
}

/// The filter's interaction is over: no result or count, an empty
/// instruction, the drawer closed and the toggle no longer highlighted; the
/// model stays.
fn assert_interaction_ended(detail: &Entity<PullRequestDetail>, cx: &mut TestAppContext) {
    detail.update(cx, |detail, cx| {
        assert!(detail.prompt_filter.result.is_none());
        assert_eq!(detail.prompt_filter_markable(), 0);
        assert_eq!(detail.prompt_filter.instruction, InstructionCheck::Empty);
        assert_eq!(detail.focus_drawer.prompt_input.read(cx).text(), "");
        assert_eq!(detail.focus_drawer.open, OpenDrawer::Closed);
        assert!(!detail.prompt_filter.is_running() && !detail.prompt_filter.has_result());
        assert_eq!(detail.prompt_filter.model, ClaudeModel::Opus);
    });
}

/// Applying a result marks the unviewed matches viewed in one action, so
/// Hide viewed hides them, ends the interaction (no result, an empty
/// instruction, the drawer closed), and Undo brings back exactly those marks.
#[gpui::test]
fn applying_marks_the_matches_viewed_and_undo_restores_them(cx: &mut TestAppContext) {
    // A shown review with Hide viewed on and a result matching two of three files.
    let directory = tempfile::tempdir().unwrap();
    let detail = shown_review(cx, directory.path());
    detail.update(cx, PullRequestDetail::toggle_hide_viewed);
    open_with_instruction(&detail, cx);
    finish_with_matches(&detail, cx);
    let markable = detail.update(cx, |detail, _| detail.prompt_filter_markable());
    assert_eq!(markable, 2);

    // The reviewer marks one match viewed by hand before applying.
    detail.update(cx, |detail, cx| {
        let index = file_index(detail, FORMATTED);
        detail.toggle_file_viewed(index, cx);
    });
    let markable = detail.update(cx, |detail, _| detail.prompt_filter_markable());
    assert_eq!(markable, 1);

    // Unmarking it again counts it again.
    detail.update(cx, |detail, cx| {
        let index = file_index(detail, FORMATTED);
        detail.toggle_file_viewed(index, cx);
        assert_eq!(detail.prompt_filter_markable(), 2);
        detail.toggle_file_viewed(index, cx);
    });

    // Apply: only the still unviewed match is marked, and the interaction ends.
    detail.update(cx, PullRequestDetail::apply_prompt_filter);
    cx.run_until_parked();
    assert_eq!(shown_state(&detail, cx, RENAMED), (true, false));
    assert_eq!(shown_state(&detail, cx, FORMATTED), (true, false));
    assert_eq!(shown_state(&detail, cx, KEPT), (false, true));
    assert_interaction_ended(&detail, cx);

    // Undo restores the applied mark only; the hand mark stays.
    detail.update(cx, PullRequestDetail::undo_viewed_files);
    assert_eq!(shown_state(&detail, cx, RENAMED), (false, true));
    assert_eq!(shown_state(&detail, cx, FORMATTED), (true, false));
    assert_eq!(shown_state(&detail, cx, KEPT), (false, true));
}

/// Dismissing a result ends the interaction the same way without marking anything.
#[gpui::test]
fn dismissing_ends_the_interaction_without_marks(cx: &mut TestAppContext) {
    // A typed instruction in the open drawer and a result matching two files.
    let directory = tempfile::tempdir().unwrap();
    let detail = shown_review(cx, directory.path());
    open_with_instruction(&detail, cx);
    finish_with_matches(&detail, cx);

    // Dismiss.
    detail.update(cx, PullRequestDetail::dismiss_prompt_filter);
    cx.run_until_parked();

    // Nothing was marked, and the interaction is over.
    for filename in [RENAMED, FORMATTED, KEPT] {
        assert_eq!(shown_state(&detail, cx, filename), (false, true));
    }
    assert_interaction_ended(&detail, cx);
}

/// A new load of the files (a new revision) drops the result, keeping the
/// instruction and the model, and a result for files no longer shown marks nothing.
#[gpui::test]
fn a_new_revision_clears_the_result_but_keeps_the_choices(cx: &mut TestAppContext) {
    // A typed instruction, a picked model and a waiting result.
    let directory = tempfile::tempdir().unwrap();
    let detail = shown_review(cx, directory.path());
    detail.update(cx, |detail, cx| {
        detail.focus_drawer.prompt_input.update(cx, |input, cx| {
            input.set_text(INSTRUCTION, cx);
        });
        detail.set_prompt_filter_model(ClaudeModel::Opus, cx);
    });
    cx.run_until_parked();
    finish_with_matches(&detail, cx);
    let stale = detail.update(cx, |detail, _| detail.prompt_filter.result.clone().unwrap());

    // A second version arrives with new commits.
    let services = detail.update(cx, |detail, _| detail.services().clone());
    let second = pull_request(1, "t2");
    services
        .cache
        .lock()
        .put_files(
            &second,
            &[
                modified(RENAMED, "renamed"),
                modified(FORMATTED, "formatted"),
                modified(KEPT, "logic"),
            ],
            &revision("head-2"),
        )
        .unwrap();
    detail.update(cx, |detail, cx| detail.show(Some(second), None, cx));
    cx.run_until_parked();

    // The result is gone; the instruction and the model stay.
    detail.update(cx, |detail, cx| {
        assert!(detail.prompt_filter.result.is_none());
        assert!(!detail.prompt_filter.is_running());
        assert_eq!(detail.prompt_filter.instruction, InstructionCheck::Fits);
        assert_eq!(detail.prompt_filter.model, ClaudeModel::Opus);
        assert_eq!(
            detail.focus_drawer.prompt_input.read(cx).text(),
            INSTRUCTION
        );
    });

    // The old result put back by hand marks nothing: its commits are not shown.
    detail.update(cx, |detail, cx| {
        detail.prompt_filter.result = Some(stale);
        detail.apply_prompt_filter(cx);
    });
    assert_eq!(shown_state(&detail, cx, RENAMED), (false, true));
}

/// The picked model is saved with the review layout and comes back in a new detail.
#[gpui::test]
fn the_picked_model_is_restored(cx: &mut TestAppContext) {
    // Pick Fable and let the batched writer save it.
    let directory = tempfile::tempdir().unwrap();
    let detail = shown_review(cx, directory.path());
    detail.update(cx, |detail, cx| {
        assert_eq!(detail.prompt_filter.model, ClaudeModel::Sonnet);
        detail.set_prompt_filter_model(ClaudeModel::Fable, cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    // A new detail reads it back.
    let services = detail.update(cx, |detail, _| detail.services().clone());
    let restored = cx.new(|cx| PullRequestDetail::new(services, cx));
    restored.update(cx, |restored, _| {
        assert_eq!(restored.prompt_filter.model, ClaudeModel::Fable);
    });
}

/// Every file viewed refuses a run with a hint that follows the marks; an
/// empty instruction refuses quietly.
#[gpui::test]
fn a_run_needs_an_instruction_and_an_unviewed_file(cx: &mut TestAppContext) {
    // An empty instruction starts nothing and says nothing.
    let directory = tempfile::tempdir().unwrap();
    let detail = shown_review(cx, directory.path());
    detail.update(cx, PullRequestDetail::start_prompt_filter);
    detail.update(cx, |detail, _| {
        assert!(!detail.prompt_filter.is_running());
        assert_eq!(detail.prompt_filter.error, None);
    });

    // With every file viewed, a fitting instruction starts nothing and explains why.
    detail.update(cx, |detail, cx| {
        detail.focus_drawer.prompt_input.update(cx, |input, cx| {
            input.set_text("Hide generated files", cx);
        });
        let all: Vec<usize> = (0..detail.loaded_files().len()).collect();
        detail.set_files_viewed(&all, true, cx);
    });
    cx.run_until_parked();
    detail.update(cx, PullRequestDetail::start_prompt_filter);
    detail.update(cx, |detail, _| {
        assert_eq!(detail.prompt_filter.instruction, InstructionCheck::Fits);
        assert!(!detail.prompt_filter.is_running());
        assert_eq!(detail.prompt_filter.error, None);
        let start = detail.prompt_filter_start_decision();
        assert_eq!(start, PromptFilterStart::EveryFileViewed);
        assert_eq!(start.hint(), Some("Every file is already viewed."));
    });

    // Unmarking one file takes the hint away and lets Filter start.
    detail.update(cx, |detail, cx| detail.toggle_file_viewed(0, cx));
    detail.update(cx, |detail, _| {
        let start = detail.prompt_filter_start_decision();
        assert_eq!(start, PromptFilterStart::Start);
        assert_eq!(start.hint(), None);
    });
}
