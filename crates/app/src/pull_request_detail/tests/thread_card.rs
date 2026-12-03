use gpui::{AppContext as _, Bounds, Context, Modifiers, Pixels, VisualTestContext, px, size};
use qd_github::{LineSide, PullRequestReviewState, ReviewThread, ThreadComment, ThreadPermissions};

use super::cached_review::{cached_services, pull_request};
use super::header::HeaderTestView;
use crate::app_services::AppServices;
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::changed_files::ChangedFiles;
use crate::pull_request_detail::loaded_file::LoadedFile;
use crate::pull_request_detail::scroll_anchor::ScrollAnchor;
use crate::pull_request_detail::thread_link_copying::COPIED_LINK_FEEDBACK;

/// The first comment's link, as GitHub sends it.
const FIRST_COMMENT_URL: &str = "https://github.com/octo/widgets/pull/7#discussion_r101";
/// The copy-link icon as drawn (`IconButton`'s icon selector: id, icon, tone)
/// before a click, and for a moment after one.
const QUIET_LINK_ICON: &str = "copy-thread-link-THREAD_1:icons/format-link.svg:Quiet";
const COPIED_CHECK_ICON: &str = "copy-thread-link-THREAD_1:icons/check.svg:Accent";
/// The avatar's size in a comment header.
const AVATAR_SIZE: f32 = 18.;
/// A card's border and top padding above its first line.
const CARD_TOP_INSET: f32 = 11.;
/// A window wide enough for a conversation header on one line.
const COMFORTABLE_WINDOW: f32 = 1200.;
/// A window so narrow that the header's actions need a line of their own.
const NARROW_WINDOW: f32 = 700.;
/// A window so narrow that the actions do not fit on one line either.
const VERY_NARROW_WINDOW: f32 = 560.;

/// The second conversation's only link.
const SECOND_THREAD_URL: &str = "https://github.com/octo/widgets/pull/7#discussion_r201";

/// The resolved conversation `thread_id` on new line `line` whose comments
/// (ids `{comment_prefix}_1`, `_2`, …) have the links `urls`: the first by
/// the viewer, pending on GitHub, with Edit and Delete; the later ones by
/// someone else, without actions.
fn conversation(thread_id: &str, comment_prefix: &str, line: u32, urls: &[&str]) -> ReviewThread {
    ReviewThread {
        id: thread_id.into(),
        path: "src/widgets/gadget.rs".into(),
        subject_type: qd_github::ThreadSubjectType::Line,
        side: LineSide::New,
        line: Some(line),
        start_line: None,
        original_line: Some(line),
        is_resolved: true,
        is_outdated: false,
        permissions: ThreadPermissions {
            can_reply: true,
            can_resolve: true,
            can_unresolve: true,
        },
        comments: urls
            .iter()
            .enumerate()
            .map(|(index, url)| {
                let is_viewers = index == 0;
                ThreadComment {
                    id: format!("{comment_prefix}_{}", index + 1),
                    url: (*url).to_owned(),
                    author_login: if is_viewers {
                        "octocat"
                    } else {
                        "widget-reviewer-bot"
                    }
                    .into(),
                    author_avatar_url: "https://avatars.example.com/u/1".into(),
                    body: "Looks good.".into(),
                    created_at: "2026-11-27T10:00:00Z".into(),
                    is_pending: is_viewers,
                    can_update: is_viewers,
                    can_delete: is_viewers,
                }
            })
            .collect(),
    }
}

/// `conversation` `THREAD_1` on the added line, its comments `COMMENT_n`.
fn thread_with_links(urls: &[&str]) -> ReviewThread {
    conversation("THREAD_1", "COMMENT", 2, urls)
}

/// A one-file review showing `threads` under their lines.
fn thread_fixture(
    services: AppServices,
    threads: Vec<ReviewThread>,
    cx: &mut Context<PullRequestDetail>,
) -> PullRequestDetail {
    use qd_github::PullRequestFile;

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
    detail.review_mut().comments.github = Some(PullRequestReviewState {
        pull_request_node_id: "PR_node".into(),
        viewer_login: "octocat".into(),
        viewer_is_author: false,
        pending_review_id: None,
        pending_review_commit: None,
        threads,
    });
    detail.rebuild_rows(ScrollAnchor::Top);
    detail
}

/// The open review of one conversation: the pane, its window and the
/// directory holding its cache, kept until the test ends.
struct OpenThread<'a> {
    pane: gpui::Entity<PullRequestDetail>,
    visual: &'a mut VisualTestContext,
    _directory: tempfile::TempDir,
}

/// Opens `thread` in a window `width` wide.
fn open_thread(cx: &mut gpui::TestAppContext, thread: ReviewThread, width: f32) -> OpenThread<'_> {
    open_threads(cx, vec![thread], width)
}

/// Opens `threads` in a window `width` wide.
fn open_threads(
    cx: &mut gpui::TestAppContext,
    threads: Vec<ReviewThread>,
    width: f32,
) -> OpenThread<'_> {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let (root, visual) = cx.add_window_view(|_, cx| {
        HeaderTestView(cx.new(|cx| thread_fixture(services, threads, cx)))
    });
    let pane = visual.update(|_, app| root.read(app).0.clone());
    visual.simulate_resize(size(px(width), px(700.)));
    visual.run_until_parked();
    OpenThread {
        pane,
        visual,
        _directory: directory,
    }
}

/// The bounds of the element with debug selector `selector`.
fn bounds_of(visual: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// The avatar, login, date and badges of a comment header keep readable gaps.
#[gpui::test]
fn comment_header_spaces_avatar_login_date_and_badges(cx: &mut gpui::TestAppContext) {
    let OpenThread { visual, .. } = open_thread(
        cx,
        thread_with_links(&[FIRST_COMMENT_URL]),
        COMFORTABLE_WINDOW,
    );
    let leading = bounds_of(visual, "thread-comment-leading-COMMENT_1");
    let login = bounds_of(visual, "thread-comment-login-COMMENT_1");
    let date = bounds_of(visual, "thread-comment-date-COMMENT_1");
    let badges = bounds_of(visual, "thread-comment-badges-COMMENT_1");

    // The avatar is the header's first item, at its left edge.
    assert_eq!(
        login.left() - (leading.left() + px(AVATAR_SIZE)),
        px(8.),
        "avatar to login"
    );
    assert_eq!(date.left() - login.right(), px(8.), "login to date");
    assert_eq!(badges.left() - date.right(), px(8.), "date to badges");
}

/// At a comfortable width the first comment's header is one line holding the
/// author, date, the Resolved badge, the link button and Resolve, at the
/// card's top: no title row above it.
#[gpui::test]
fn first_comment_header_carries_the_conversation_on_one_line(cx: &mut gpui::TestAppContext) {
    let OpenThread { visual, .. } = open_thread(
        cx,
        thread_with_links(&[FIRST_COMMENT_URL]),
        COMFORTABLE_WINDOW,
    );
    let card = bounds_of(visual, "thread-card-THREAD_1");
    let header = bounds_of(visual, "thread-comment-header-COMMENT_1");
    let login = bounds_of(visual, "thread-comment-login-COMMENT_1");

    // Every part shares the login's line.
    for part in [
        "thread-comment-date-COMMENT_1",
        "thread-comment-badges-COMMENT_1",
        "copy-thread-link-THREAD_1",
        "edit-comment-COMMENT_1",
        "resolve-THREAD_1",
    ] {
        let center = bounds_of(visual, part).center().y;
        assert!(
            (center - login.center().y).abs() <= px(1.),
            "{part} is off the login's line"
        );
    }

    // The header starts the card, the badges come before the actions, and
    // Resolve ends the line at the card's right.
    assert_eq!(header.top(), card.top() + px(CARD_TOP_INSET));
    let badges = bounds_of(visual, "thread-comment-badges-COMMENT_1");
    let link = bounds_of(visual, "copy-thread-link-THREAD_1");
    assert!(link.left() > badges.right());
    assert_eq!(
        bounds_of(visual, "resolve-THREAD_1").right(),
        header.right()
    );
}

/// In a narrow pane the actions move onto a line of their own at the right,
/// clear of the login; in a very narrow one they wrap among themselves,
/// still inside the card.
#[gpui::test]
fn narrow_header_wraps_its_actions_below_the_author(cx: &mut gpui::TestAppContext) {
    // Narrow: the actions share one line below the author, ending at the right.
    let OpenThread { visual, .. } =
        open_thread(cx, thread_with_links(&[FIRST_COMMENT_URL]), NARROW_WINDOW);
    let header = bounds_of(visual, "thread-comment-header-COMMENT_1");
    let login = bounds_of(visual, "thread-comment-login-COMMENT_1");
    let link = bounds_of(visual, "copy-thread-link-THREAD_1");
    let resolve = bounds_of(visual, "resolve-THREAD_1");
    assert!(link.top() >= login.bottom(), "{link:?} overlaps {login:?}");
    assert!((link.center().y - resolve.center().y).abs() <= px(1.));
    assert_eq!(resolve.right(), header.right());

    // Very narrow: every action stays below the author and inside the header.
    let OpenThread { visual, .. } = open_thread(
        cx,
        thread_with_links(&[FIRST_COMMENT_URL]),
        VERY_NARROW_WINDOW,
    );
    let header = bounds_of(visual, "thread-comment-header-COMMENT_1");
    let login = bounds_of(visual, "thread-comment-login-COMMENT_1");
    let link = bounds_of(visual, "copy-thread-link-THREAD_1");
    let resolve = bounds_of(visual, "resolve-THREAD_1");
    for action in [
        link,
        bounds_of(visual, "edit-comment-COMMENT_1"),
        bounds_of(visual, "delete-comment-COMMENT_1"),
        resolve,
    ] {
        assert!(
            action.top() >= login.bottom(),
            "{action:?} overlaps {login:?}"
        );
        assert!(action.left() >= header.left() && action.right() <= header.right());
    }
    assert!(
        resolve.top() >= link.bottom(),
        "the actions did not wrap among themselves"
    );
}

/// A comment without actions (a later one by someone else) gets no room for
/// them: in a very narrow pane, where its author and date wrap, its header
/// is exactly as tall as they are.
#[gpui::test]
fn comment_without_actions_takes_no_room_for_them(cx: &mut gpui::TestAppContext) {
    let OpenThread { visual, .. } = open_thread(
        cx,
        thread_with_links(&[FIRST_COMMENT_URL, SECOND_THREAD_URL]),
        VERY_NARROW_WINDOW,
    );
    let header = bounds_of(visual, "thread-comment-header-COMMENT_2");
    let leading = bounds_of(visual, "thread-comment-leading-COMMENT_2");
    let login = bounds_of(visual, "thread-comment-login-COMMENT_2");
    let date = bounds_of(visual, "thread-comment-date-COMMENT_2");
    assert!(
        date.top() >= login.bottom(),
        "the author and date did not wrap"
    );
    assert_eq!(header.size.height, leading.size.height);
}

/// Clicking the link button (on a comment still pending on GitHub) copies
/// the first comment's link and confirms it for a moment; a second click
/// starts the moment again.
#[gpui::test]
fn copy_link_button_copies_and_confirms_for_a_moment(cx: &mut gpui::TestAppContext) {
    let OpenThread { pane, visual, .. } = open_thread(
        cx,
        thread_with_links(&[
            FIRST_COMMENT_URL,
            "https://github.com/octo/widgets/pull/7#discussion_r102",
        ]),
        COMFORTABLE_WINDOW,
    );
    let is_copied = |visual: &mut VisualTestContext| {
        visual.update(|_, app| pane.read(app).is_thread_link_copied("THREAD_1"))
    };
    let click_link = |visual: &mut VisualTestContext| {
        let link = bounds_of(visual, "copy-thread-link-THREAD_1");
        visual.simulate_click(link.center(), Modifiers::none());
    };
    let wait = |visual: &mut VisualTestContext, time: std::time::Duration| {
        visual.executor().advance_clock(time);
        visual.run_until_parked();
    };
    let step = COPIED_LINK_FEEDBACK / 3;

    // gpui's test window keeps every debug selector ever painted, so what is
    // drawn shows as a selector appearing, never as one going away.
    let has_drawn =
        |visual: &mut VisualTestContext, icon: &'static str| visual.debug_bounds(icon).is_some();

    // Before a click the button has drawn the quiet link icon only.
    assert!(has_drawn(visual, QUIET_LINK_ICON));
    assert!(!has_drawn(visual, COPIED_CHECK_ICON));

    // The click puts the first comment's link on the clipboard and draws the
    // accent check.
    click_link(visual);
    let copied = visual.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(FIRST_COMMENT_URL));
    assert!(is_copied(visual));
    assert!(has_drawn(visual, COPIED_CHECK_ICON));

    // A second click before the end starts the confirmation again.
    wait(visual, step * 2);
    click_link(visual);
    wait(visual, step * 2);
    assert!(is_copied(visual));

    // It ends once its full time has passed since the last click.
    wait(visual, step * 2);
    assert!(!is_copied(visual));
}

/// Copying another conversation's link moves the confirmation to it.
#[gpui::test]
fn copying_another_link_clears_the_first_confirmation(cx: &mut gpui::TestAppContext) {
    let OpenThread { pane, visual, .. } = open_threads(
        cx,
        vec![
            thread_with_links(&[FIRST_COMMENT_URL]),
            conversation("THREAD_2", "REMARK", 1, &[SECOND_THREAD_URL]),
        ],
        COMFORTABLE_WINDOW,
    );
    let copied_threads = |visual: &mut VisualTestContext| {
        visual.update(|_, app| {
            let detail = pane.read(app);
            [
                detail.is_thread_link_copied("THREAD_1"),
                detail.is_thread_link_copied("THREAD_2"),
            ]
        })
    };

    let first = bounds_of(visual, "copy-thread-link-THREAD_1");
    visual.simulate_click(first.center(), Modifiers::none());
    assert_eq!(copied_threads(visual), [true, false]);

    let second = bounds_of(visual, "copy-thread-link-THREAD_2");
    visual.simulate_click(second.center(), Modifiers::none());
    assert_eq!(copied_threads(visual), [false, true]);
    let copied = visual.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(SECOND_THREAD_URL));
}

/// A link that is not `https://` offers no button; the rest of the header stays.
#[gpui::test]
fn non_https_link_offers_no_button(cx: &mut gpui::TestAppContext) {
    let OpenThread { visual, .. } = open_thread(
        cx,
        thread_with_links(&["http://github.com/octo/widgets/pull/7#discussion_r101"]),
        COMFORTABLE_WINDOW,
    );
    assert!(visual.debug_bounds("copy-thread-link-THREAD_1").is_none());
    assert!(visual.debug_bounds("resolve-THREAD_1").is_some());
}

/// A conversation without comments still shows its badges and Resolve / Reopen.
#[gpui::test]
fn conversation_without_comments_keeps_its_actions(cx: &mut gpui::TestAppContext) {
    let OpenThread { visual, .. } = open_thread(cx, thread_with_links(&[]), COMFORTABLE_WINDOW);
    assert!(visual.debug_bounds("resolve-THREAD_1").is_some());
    assert!(visual.debug_bounds("copy-thread-link-THREAD_1").is_none());
}
