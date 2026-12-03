//! Comments on any shown line: lines revealed from the file take a comment
//! like the patch's lines, and a range can run over a former hunk boundary.

use gpui::{Context, Modifiers};
use qd_cache::{DiffLayout, NoteAnchor, NoteDestination, ReviewScope, UiStateStore};
use qd_github::{LineSide, PullRequestFile, PullRequestReviewState};

use super::cached_review::{cached_services, pull_request};
use super::split_comments::{click, drag, expect_anchor};
use crate::app_services::AppServices;
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::changed_files::ChangedFiles;
use crate::pull_request_detail::loaded_file::LoadedFile;
use crate::pull_request_detail::scroll_anchor::ScrollAnchor;
use crate::ui_state::UiStateRecorder;

/// Two hunks of a ten-line file (lines 2 and 8 changed).
const PATCH: &str = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -7,3 +7,3 @@\n g\n-h\n+H\n i";
/// The file after the change.
const TEXT: &str = "a\nB\nc\nd\ne\nf\ng\nH\ni\nj\n";
/// The shown head and base, full commit ids, so file comments can link lines.
pub(in crate::pull_request_detail) const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";
pub(in crate::pull_request_detail) const BASE: &str = "b1d0952c9ed577acfe701ca70a8e2b66a248f67a";

/// Pull request 1 (`octo/widgets#1`) at [`HEAD`] and [`BASE`], its
/// conversations read without a pending review, its one file `a.txt` shown
/// unified with lines 4–6 revealed between its two hunks, which joins them;
/// new comments go to `destination`.
///
/// Rows: 0 summary, 1 file header, 2 hunk header, 3 `a`, 4 `-b`, 5 `+B`,
/// 6 `c`, 7–9 `d e f` (revealed), 10 `g`, 11 `-h`, 12 `+H`, 13 `i`, then
/// the bar over the hidden last line; an open composer or a card adds a row
/// under its line.
pub(in crate::pull_request_detail) fn revealed_fixture(
    services: AppServices,
    destination: NoteDestination,
    cx: &mut Context<PullRequestDetail>,
) -> PullRequestDetail {
    revealing_fixture(services, destination, 4..7, cx)
}

/// [`revealed_fixture`] showing the lines `revealed` (new numbers, end
/// excluded) of the file's text instead.
fn revealing_fixture(
    services: AppServices,
    destination: NoteDestination,
    revealed: std::ops::Range<u32>,
    cx: &mut Context<PullRequestDetail>,
) -> PullRequestDetail {
    let mut detail = PullRequestDetail::new(services, cx);
    detail.pull_request = Some(pull_request(1, "version"));
    detail.diff_settings.layout = DiffLayout::Unified;
    let file = PullRequestFile {
        filename: "a.txt".into(),
        previous_filename: None,
        status: "modified".into(),
        additions: 2,
        deletions: 2,
        patch: Some(PATCH.into()),
        sha: None,
    };
    let loaded =
        LoadedFile::build_revealing(file, detail.diff_settings.diff_options(), TEXT, revealed)
            .unwrap();
    detail.changed_files = Some(ChangedFiles::Loaded(vec![loaded]));
    detail.viewed_scope = Some(ReviewScope::PullRequest(1));
    detail.shown_head_sha = Some(HEAD.into());
    detail.shown_base_sha = Some(BASE.into());
    detail.review.comments.head_sha = Some(HEAD.into());
    detail.review.comments.base_sha = Some(BASE.into());
    detail.review.comments.github = Some(PullRequestReviewState {
        pull_request_node_id: "PR_node".into(),
        viewer_login: "octocat".into(),
        viewer_is_author: false,
        pending_review_id: None,
        pending_review_commit: None,
        threads: vec![],
    });
    detail.set_comment_destination(destination, cx);
    detail.rebuild_rows(ScrollAnchor::Top);
    detail
}

/// A revealed line's `+` opens a composer on it, Shift-click stretches the
/// comment into the next hunk, and the local note saves with those lines
/// and the code shown around them.
#[gpui::test]
fn revealed_lines_take_comments_and_ranges_cross_former_hunk_boundaries(
    cx: &mut gpui::TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let (pane, visual) =
        cx.add_window_view(|_, cx| revealed_fixture(services, NoteDestination::Local, cx));

    // The revealed line `e` (new line 5) opens a composer on itself.
    click("comment-line-8", Modifiers::default(), visual);
    expect_anchor(&pane, LineSide::New, None, 5, visual);

    // Shift-click on `+H` (new line 8, a row lower under the open composer)
    // stretches it over the old hunk boundary.
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    click("comment-line-13", shift, visual);
    expect_anchor(&pane, LineSide::New, Some(5), 8, visual);

    // Saved, the note keeps those lines and quotes the code shown around them.
    visual.simulate_input("Rename these");
    visual.update(|window, app| pane.update(app, |detail, cx| detail.save_editor(window, cx)));
    visual.run_until_parked();
    visual.update(|_, app| app.global_mut::<UiStateRecorder>().flush_on_quit());
    let notes = UiStateStore::open(&directory.path().join("cache"))
        .unwrap()
        .review_notes(&ReviewScope::PullRequest(1), NoteDestination::Local)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(
        notes[0].anchor,
        NoteAnchor::Line {
            side: LineSide::New,
            line: 8,
            start_line: Some(5)
        }
    );
    assert_eq!(
        notes[0].excerpt.as_deref(),
        Some(" c\n d\n e\n f\n g\n-h\n+H\n")
    );

    // A drag from the first hunk's context over the revealed lines into the
    // second hunk's context selects them all.
    drag("comment-line-6", "comment-line-10", visual);
    click("selected-lines-comment", Modifiers::default(), visual);
    expect_anchor(&pane, LineSide::New, Some(3), 7, visual);
}

/// Whether the element with debug selector `selector` is drawn.
fn is_drawn(visual: &mut gpui::VisualTestContext, selector: &str) -> bool {
    visual
        .debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
        .is_some()
}

/// A GitHub comment on a revealed line says before anything is typed that
/// it goes to GitHub as a comment on the file linking the lines, and offers
/// no suggested change; one on a changed line says nothing and offers it.
/// Saved, the draft beyond the patch carries the "File comment" mark.
#[gpui::test]
fn github_drafts_beyond_the_patch_say_how_they_go(cx: &mut gpui::TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let (pane, visual) =
        cx.add_window_view(|_, cx| revealed_fixture(services, NoteDestination::GitHub, cx));

    // A changed line inside the patch: no notice, Suggest change offered.
    click("comment-line-5", Modifiers::default(), visual);
    expect_anchor(&pane, LineSide::New, None, 2, visual);
    assert!(!is_drawn(visual, "composer-file-comment-notice"));
    assert!(is_drawn(visual, "composer-suggest-change"));
    visual.update(|window, app| pane.update(app, |detail, cx| detail.close_editor(window, cx)));
    visual.run_until_parked();

    // A revealed line: the notice names the line, and no suggestion is offered.
    click("comment-line-8", Modifiers::default(), visual);
    expect_anchor(&pane, LineSide::New, None, 5, visual);
    assert!(is_drawn(visual, "composer-file-comment-notice"));
    // (Read from the editor: the list can keep an earlier frame's bounds
    // of a row it did not draw again, so a missing button is not looked up.)
    let (has_suggestion, notice) = visual.update(|_, app| {
        let editor = pane.read(app).review().editor.as_ref().unwrap();
        (
            editor.suggestion_source.is_some(),
            editor
                .github_placement
                .as_ref()
                .unwrap()
                .notice(LineSide::New),
        )
    });
    assert!(!has_suggestion);
    assert_eq!(
        notice.as_deref(),
        Some(
            "GitHub's API takes line comments only on changed lines and their context. This is sent as a comment on the file, with a link to line 5."
        )
    );

    // Saved as a draft, it is marked as a file comment; the local view of it is not.
    visual.simulate_input("Why here?");
    visual.update(|window, app| pane.update(app, |detail, cx| detail.save_editor(window, cx)));
    visual.run_until_parked();
    let id = visual.update(|_, app| {
        let review = pane.read(app).review();
        assert_eq!(review.comments.notes.len(), 1);
        let id = review.comments.notes[0].id;
        assert!(review.file_comment_drafts.contains(&id));
        id
    });
    assert!(is_drawn(
        visual,
        &format!(
            "file-comment-mark-{}",
            crate::pull_request_detail::review_comments::note_key(id)
        )
    ));
}

/// Cards under the file header whose lines the diff hides (a draft beyond
/// the patch after a relaunch, a comment GitHub's website made outside the
/// hunks) offer Show in file, which reveals their lines so each sits under
/// its line; the website's comment says its line until then.
#[gpui::test]
fn show_in_file_reveals_the_lines_of_a_card_under_the_header(cx: &mut gpui::TestAppContext) {
    use qd_cache::{NoteId, ReviewNote};
    use qd_github::{ReviewThread, ThreadPermissions, ThreadSubjectType};

    use crate::pull_request_detail::card_place::CardPlace;
    use crate::pull_request_detail::detail_row::DetailRow;
    use crate::pull_request_detail::thread_label::ThreadLabel;

    // Lines 4–6 hidden between the hunks (line 10 revealed: the text is here).
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let (pane, visual) = cx.add_window_view(|_, cx| {
        let mut detail = revealing_fixture(services, NoteDestination::GitHub, 10..11, cx);
        detail.review.comments.notes.push(ReviewNote {
            id: NoteId::generate(),
            destination: NoteDestination::GitHub,
            scope: ReviewScope::PullRequest(1),
            path: "a.txt".into(),
            head_sha: Some(HEAD.into()),
            base_sha: Some(BASE.into()),
            excerpt: None,
            anchor: NoteAnchor::Line {
                side: LineSide::New,
                line: 5,
                start_line: None,
            },
            body: "Kept from before the relaunch".into(),
            created_at: 0,
            updated_at: 0,
        });
        let state = detail.review.comments.github.as_mut().unwrap();
        state.threads.push(ReviewThread {
            id: "T_website".into(),
            path: "a.txt".into(),
            subject_type: ThreadSubjectType::Line,
            side: LineSide::New,
            line: Some(4),
            start_line: None,
            original_line: Some(4),
            is_resolved: false,
            is_outdated: false,
            permissions: ThreadPermissions::default(),
            comments: vec![],
        });
        detail.rebuild_rows(ScrollAnchor::Top);
        detail
    });
    let card_places = |visual: &mut gpui::VisualTestContext| {
        visual.update(|_, app| {
            let rows = &pane.read(app).rows;
            (0..rows.len())
                .filter_map(|index| match rows.get(index) {
                    Some(DetailRow::CommentCard { card, place, .. }) => Some((card, place)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };

    // Both cards sit under the header; the website's says its line, and both offer Show in file.
    assert_eq!(
        card_places(visual),
        [(0, CardPlace::UnderHeader), (1, CardPlace::UnderHeader)]
    );
    visual.update(|_, app| {
        let detail = pane.read(app);
        let thread = &detail.review().comments.github.as_ref().unwrap().threads[0];
        assert_eq!(
            ThreadLabel::decide(thread, None, CardPlace::UnderHeader),
            ThreadLabel::Lines("Line 4".into())
        );
        assert!(detail.card_lines_to_reveal(0).is_some());
        assert!(detail.card_lines_to_reveal(1).is_some());
    });
    assert!(visual.debug_bounds("show-in-file-0").is_some());

    // Show in file on the draft reveals lines 2–8 (5 and three around): both cards sit under their lines.
    click("show-in-file-1", Modifiers::default(), visual);
    assert_eq!(
        card_places(visual),
        [(0, CardPlace::OnLine), (1, CardPlace::OnLine)]
    );
    visual.update(|_, app| {
        let detail = pane.read(app);
        assert!(detail.card_lines_to_reveal(1).is_none());
        let shown = &detail.loaded_files()[0].diff;
        assert_eq!(shown.hunks().len(), 1, "the revealed lines join both hunks");
    });
}
