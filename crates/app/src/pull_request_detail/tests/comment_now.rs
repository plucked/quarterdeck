use gpui::{AppContext as _, Bounds, Context, Modifiers, Pixels, VisualTestContext, px, size};
use qd_cache::{NoteDestination, ReviewScope};
use qd_github::{
    LineSide, PullRequestFile, PullRequestReviewState, ReviewThread, ThreadComment,
    ThreadPermissions,
};

use super::cached_review::{cached_services, pull_request};
use super::header::HeaderTestView;
use crate::app_services::AppServices;
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::changed_files::ChangedFiles;
use crate::pull_request_detail::comment_now::CommentNow;
use crate::pull_request_detail::comment_now_block::CommentNowBlock;
use crate::pull_request_detail::comment_range::CommentRange;
use crate::pull_request_detail::loaded_file::LoadedFile;
use crate::pull_request_detail::post_outcome::PostOutcome;
use crate::pull_request_detail::scroll_anchor::ScrollAnchor;
use crate::pull_request_detail::single_comment_kind::SingleCommentKind;

/// A window wide enough for the composer's hint and buttons on one line.
pub(in crate::pull_request_detail) const COMFORTABLE_WINDOW: f32 = 1200.;
/// A window so narrow that the hint takes a line of its own above the buttons.
const NARROW_WINDOW: f32 = 760.;
/// A window so narrow that the buttons wrap among themselves.
const VERY_NARROW_WINDOW: f32 = 560.;
/// The composer's button row's gap (`gap_2`).
const BUTTON_GAP: f32 = 8.;
/// The composer's padding left and right (`px_4`).
const COMPOSER_PADDING: f32 = 16.;

/// Where the composer's buttons go at a window width.
#[derive(Clone, Copy, Debug)]
enum ButtonLines {
    /// On the hint's line, after it.
    BesideHint,
    /// On one line of their own below the hint.
    BelowHint,
    /// Wrapped among themselves.
    Wrapped,
}

/// What the test review knows of GitHub's conversations.
#[derive(Clone, Copy)]
pub(in crate::pull_request_detail) enum Conversations {
    /// Never read (the offline client reads nothing).
    NotRead,
    /// Read, without a pending review of the viewer's.
    Read,
    /// Read, with a pending review of the viewer's on GitHub.
    ReadWithPendingReview,
}

/// A one-file review of pull request 1 at a known head and base, new
/// comments going to `destination`, its conversations as `conversations` says.
fn composer_fixture(
    services: AppServices,
    destination: NoteDestination,
    conversations: Conversations,
    cx: &mut Context<PullRequestDetail>,
) -> PullRequestDetail {
    let mut detail = PullRequestDetail::new(services, cx);
    detail.pull_request = Some(pull_request(1, "version"));
    let file = PullRequestFile {
        filename: "src/widgets/gadget.rs".into(),
        previous_filename: None,
        status: "modified".into(),
        additions: 1,
        deletions: 1,
        patch: Some("@@ -1,2 +1,2 @@\n context\n-old\n+new".into()),
        sha: None,
    };
    let loaded = LoadedFile::build(file, detail.diff_settings.diff_options());
    detail.changed_files = Some(ChangedFiles::Loaded(vec![loaded]));
    detail.viewed_scope = Some(ReviewScope::PullRequest(1));
    detail.shown_head_sha = Some("head".into());
    detail.shown_base_sha = Some("base".into());
    detail.review.comments.head_sha = Some("head".into());
    detail.review.comments.base_sha = Some("base".into());
    let pending_review_id = match conversations {
        Conversations::NotRead => None,
        Conversations::Read => Some(None),
        Conversations::ReadWithPendingReview => Some(Some("REVIEW_1".to_owned())),
    };
    detail.review.comments.github =
        pending_review_id.map(|pending_review_id| PullRequestReviewState {
            pull_request_node_id: "PR_node".into(),
            viewer_login: "octocat".into(),
            viewer_is_author: false,
            pending_review_commit: pending_review_id.as_ref().map(|_| "head".to_owned()),
            pending_review_id,
            threads: vec![],
        });
    detail.set_comment_destination(destination, cx);
    detail.rebuild_rows(ScrollAnchor::Top);
    detail
}

/// The open review: the pane, its window and the directory holding its
/// cache, kept until the test ends.
pub(in crate::pull_request_detail) struct OpenComposer<'a> {
    pub(in crate::pull_request_detail) pane: gpui::Entity<PullRequestDetail>,
    pub(in crate::pull_request_detail) visual: &'a mut VisualTestContext,
    /// Holds the review's cache until the test ends.
    pub(in crate::pull_request_detail) directory: tempfile::TempDir,
}

/// Opens the review in a window `width` wide with a new comment on the added
/// line being written, holding `text`.
pub(in crate::pull_request_detail) fn open_composer<'a>(
    cx: &'a mut gpui::TestAppContext,
    destination: NoteDestination,
    conversations: Conversations,
    width: f32,
    text: &str,
) -> OpenComposer<'a> {
    cx.update(crate::app_commands::install_app_commands);
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let (root, visual) = cx.add_window_view(|_, cx| {
        HeaderTestView(cx.new(|cx| composer_fixture(services, destination, conversations, cx)))
    });
    let pane = visual.update(|_, app| root.read(app).0.clone());
    visual.simulate_resize(size(px(width), px(700.)));
    visual.run_until_parked();
    visual.update(|window, app| {
        pane.update(app, |detail, cx| {
            detail.open_range_composer(
                CommentRange::ending_at(0, LineSide::New, 2, None),
                window,
                cx,
            );
        });
    });
    visual.run_until_parked();
    visual.simulate_input(text);
    visual.run_until_parked();
    OpenComposer {
        pane,
        visual,
        directory,
    }
}

/// What the open editor holds: its text and what it says about Comment now.
pub(in crate::pull_request_detail) fn editor_state(
    pane: &gpui::Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> Option<(String, Option<String>)> {
    visual.update(|_, app| {
        let editor = pane.read(app).review().editor.as_ref()?;
        Some((
            editor.text.read(app).text().to_owned(),
            editor
                .post_outcome
                .as_ref()
                .map(|outcome| outcome.text().to_string()),
        ))
    })
}

/// Whether the open editor offers Comment now, and how it stands.
fn comment_now(
    pane: &gpui::Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> CommentNow {
    visual.update(|_, app| pane.read(app).comment_now(app))
}

/// How many notes (drafts and local notes) the review holds, and whether a
/// single comment is being posted.
fn notes_and_post(
    pane: &gpui::Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
) -> (usize, bool) {
    visual.update(|_, app| {
        let review = pane.read(app).review();
        (review.comments.notes.len(), review.single_post.is_some())
    })
}

/// The bounds of the element with debug selector `selector`.
fn bounds_of(visual: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Without a GitHub client, ⇧⌘↩ on a new comment says so where the hint
/// is, keeping the editor and its text and adding no note; the next
/// keystroke clears it.
#[gpui::test]
fn comment_now_offline_says_github_is_not_connected(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::NotRead,
        COMFORTABLE_WINDOW,
        "Ship it",
    );
    assert_eq!(comment_now(&pane, visual), CommentNow::Ready);
    assert!(visual.debug_bounds("composer-now").is_some());

    // The keys post right away, which fails at once without a client.
    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some((
            "Ship it".to_owned(),
            Some("GitHub is not connected.".to_owned())
        ))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
    assert!(visual.debug_bounds("composer-hint").is_some());

    // Typing again clears the error.
    visual.simulate_input("!");
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some(("Ship it!".to_owned(), None))
    );
}

/// With a pending review on GitHub, Comment now is disabled with the
/// reason in the hint, and neither ⇧⌘↩ nor a click on it does anything.
#[gpui::test]
fn pending_review_disables_comment_now(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::ReadWithPendingReview,
        COMFORTABLE_WINDOW,
        "Ship it",
    );
    let now = comment_now(&pane, visual);
    assert_eq!(now, CommentNow::Blocked(CommentNowBlock::PendingReview));
    assert!(
        now.hint(SingleCommentKind::Comment)
            .unwrap()
            .starts_with("You have a pending review on GitHub")
    );

    // Neither the keys nor the button post, fail or change the text.
    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();
    let button = bounds_of(visual, "composer-now");
    visual.simulate_click(button.center(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some(("Ship it".to_owned(), None))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
}

/// A local note's editor offers no Comment now, and ⇧⌘↩ neither saves it
/// nor breaks its line.
#[gpui::test]
fn local_note_editor_has_no_comment_now(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::Local,
        Conversations::Read,
        COMFORTABLE_WINDOW,
        "Check the size",
    );
    assert_eq!(comment_now(&pane, visual), CommentNow::Absent);
    assert!(visual.debug_bounds("composer-save").is_some());
    assert!(visual.debug_bounds("composer-now").is_none());

    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some(("Check the size".to_owned(), None))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
}

/// ⌘↩ still adds the comment to the review as a GitHub draft.
#[gpui::test]
fn cmd_enter_still_adds_a_draft(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::Read,
        COMFORTABLE_WINDOW,
        "Ship it",
    );
    visual.simulate_keystrokes("cmd-enter");
    visual.run_until_parked();
    assert_eq!(editor_state(&pane, visual), None);
    let draft = visual.update(|_, app| {
        let notes = &pane.read(app).review().comments.notes;
        assert_eq!(notes.len(), 1);
        (notes[0].destination, notes[0].body.clone())
    });
    assert_eq!(draft, (NoteDestination::GitHub, "Ship it".to_owned()));
}

/// The composer's buttons stay inside it, with real gaps between those
/// sharing a line: at a comfortable width all on the hint's line, in a
/// narrow pane on a line below the hint, in a very narrow one wrapped
/// among themselves.
#[gpui::test]
fn composer_buttons_keep_their_gaps_inside_the_composer(cx: &mut gpui::TestAppContext) {
    for (width, expected) in [
        (COMFORTABLE_WINDOW, ButtonLines::BesideHint),
        (NARROW_WINDOW, ButtonLines::BelowHint),
        (VERY_NARROW_WINDOW, ButtonLines::Wrapped),
    ] {
        let OpenComposer { visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            width,
            "Ship it",
        );
        let composer = bounds_of(visual, "comment-composer");
        let hint = bounds_of(visual, "composer-hint");
        let buttons = [
            bounds_of(visual, "composer-cancel"),
            bounds_of(visual, "composer-now"),
            bounds_of(visual, "composer-save"),
        ];

        // Everything stays inside the composer's padding.
        for part in buttons.iter().chain([&hint]) {
            assert!(
                part.left() >= composer.left() + px(COMPOSER_PADDING)
                    && part.right() <= composer.right() - px(COMPOSER_PADDING),
                "{part:?} leaves {composer:?} at {width}"
            );
        }

        // Neighbours on one line keep the row's gap; save ends the row on the right.
        for pair in buttons.windows(2) {
            let is_same_line = (pair[0].center().y - pair[1].center().y).abs() <= px(1.);
            if is_same_line {
                assert_eq!(
                    pair[1].left() - pair[0].right(),
                    px(BUTTON_GAP),
                    "gap at {width}"
                );
            } else {
                assert!(pair[1].top() >= pair[0].bottom(), "overlap at {width}");
            }
        }
        let save = buttons[2];
        let lines: Vec<bool> = buttons
            .windows(2)
            .map(|pair| (pair[0].center().y - pair[1].center().y).abs() <= px(1.))
            .collect();
        match expected {
            ButtonLines::BesideHint => {
                assert_eq!(lines, [true, true]);
                assert!((hint.center().y - save.center().y).abs() <= px(1.));
                assert_eq!(buttons[0].left() - hint.right(), px(BUTTON_GAP));
            }
            ButtonLines::BelowHint => {
                assert_eq!(lines, [true, true]);
                assert!(buttons[0].top() >= hint.bottom());
            }
            ButtonLines::Wrapped => assert!(lines.contains(&false), "nothing wrapped at {width}"),
        }
    }
}

/// A conversation on the added line by someone else, which the viewer may answer.
fn conversation() -> ReviewThread {
    ReviewThread {
        id: "THREAD_1".into(),
        path: "src/widgets/gadget.rs".into(),
        subject_type: qd_github::ThreadSubjectType::Line,
        side: LineSide::New,
        line: Some(2),
        start_line: None,
        original_line: Some(2),
        is_resolved: false,
        is_outdated: false,
        permissions: ThreadPermissions {
            can_reply: true,
            can_resolve: false,
            can_unresolve: false,
        },
        comments: vec![ThreadComment {
            id: "COMMENT_1".into(),
            url: "https://github.com/octo/widgets/pull/1#discussion_r1".into(),
            author_login: "widget-reviewer".into(),
            author_avatar_url: String::new(),
            body: "Why the new size?".into(),
            created_at: "2026-11-27T10:00:00Z".into(),
            is_pending: false,
            can_update: false,
            can_delete: false,
        }],
    }
}

/// A reply offers Reply now beside Add reply; offline, ⇧⌘↩ says GitHub is
/// not connected in the reply editor and keeps the reply.
#[gpui::test]
fn reply_now_is_offered_in_a_conversation(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::Read,
        COMFORTABLE_WINDOW,
        "",
    );

    // Show a conversation instead of the new comment, and reply to it.
    visual.update(|window, app| {
        pane.update(app, |detail, cx| {
            detail.close_editor(window, cx);
            if let Some(state) = &mut detail.review_mut().comments.github {
                state.threads = vec![conversation()];
            }
            detail.rebuild_rows(ScrollAnchor::Top);
        });
    });
    visual.run_until_parked();
    let reply = bounds_of(visual, "reply-open-THREAD_1");
    visual.simulate_click(reply.center(), Modifiers::none());
    visual.run_until_parked();
    visual.simulate_input("Because of the gadget.");
    visual.run_until_parked();
    assert_eq!(comment_now(&pane, visual), CommentNow::Ready);
    assert!(visual.debug_bounds("reply-THREAD_1-now").is_some());
    assert!(visual.debug_bounds("reply-THREAD_1-hint").is_some());

    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some((
            "Because of the gadget.".to_owned(),
            Some("GitHub is not connected.".to_owned())
        ))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
}

/// ⇧⌘↩ in the review summary's editor posts nothing and inserts nothing:
/// only comment editors act on it.
#[gpui::test]
fn summary_editor_ignores_cmd_shift_enter(cx: &mut gpui::TestAppContext) {
    use crate::pull_request_detail::side_panel_tab::SidePanelTab;

    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::Read,
        COMFORTABLE_WINDOW,
        "Ship it",
    );

    // Write a summary in the Review tab's editor.
    let summary = visual.update(|window, app| {
        pane.update(app, |detail, cx| {
            detail.show_side_panel_tab(SidePanelTab::Review, cx);
            let summary = detail.review().summary_editor.clone().unwrap();
            summary.read(cx).focus(window);
            summary
        })
    });
    visual.run_until_parked();
    visual.simulate_input("Looks good");
    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();

    // Nothing posted, saved or inserted anywhere.
    let summary_text = visual.update(|_, app| summary.read(app).text().to_owned());
    assert_eq!(summary_text, "Looks good");
    assert_eq!(
        editor_state(&pane, visual),
        Some(("Ship it".to_owned(), None))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
}

/// In Markdown Preview ⇧⌘↩ reaches the composer as in the editor (here,
/// offline, saying GitHub is not connected) and changes no text.
#[gpui::test]
fn preview_forwards_cmd_shift_enter_to_the_composer(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::Read,
        COMFORTABLE_WINDOW,
        "Ship it",
    );
    let preview = bounds_of(visual, "Preview");
    visual.simulate_click(preview.center(), Modifiers::none());
    visual.run_until_parked();
    let is_previewing = visual.update(|window, app| {
        let text = pane
            .read(app)
            .review()
            .editor
            .as_ref()
            .unwrap()
            .text
            .read(app);
        text.focus(window);
        text.is_previewing()
    });
    assert!(is_previewing);
    visual.simulate_keystrokes("cmd-shift-enter");
    visual.run_until_parked();
    assert_eq!(
        editor_state(&pane, visual),
        Some((
            "Ship it".to_owned(),
            Some("GitHub is not connected.".to_owned())
        ))
    );
    assert_eq!(notes_and_post(&pane, visual), (0, false));
}

/// When only the line before the buttons changes (an error longer than the
/// hint, in a narrow pane), the composer grows to hold it, its buttons
/// still inside: its row was measured again.
#[gpui::test]
fn composer_grows_with_a_longer_line_before_its_buttons(cx: &mut gpui::TestAppContext) {
    let OpenComposer { pane, visual, .. } = open_composer(
        cx,
        NoteDestination::GitHub,
        Conversations::Read,
        VERY_NARROW_WINDOW,
        "Ship it",
    );
    let before = bounds_of(visual, "comment-composer");
    visual.update(|_, app| {
        pane.update(app, |detail, cx| {
            if let Some(editor) = &mut detail.review_mut().editor {
                editor.post_outcome = Some(PostOutcome::Failed(
                    "GitHub API returned 502: the server did not answer in time, so the comment may or may not have arrived. It may have been posted: check the conversation before trying again.".into(),
                ));
            }
            detail.remeasure_editor_row();
            cx.notify();
        });
    });
    visual.run_until_parked();
    let composer = bounds_of(visual, "comment-composer");
    let hint = bounds_of(visual, "composer-hint");
    let save = bounds_of(visual, "composer-save");
    assert!(composer.size.height > before.size.height);
    assert!(hint.bottom() <= composer.bottom());
    assert!(save.bottom() <= composer.bottom());
}
