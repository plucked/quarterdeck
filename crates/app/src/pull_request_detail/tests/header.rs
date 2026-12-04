use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, Render, TestAppContext, Window, div,
    prelude::*, px, size,
};
use qd_github::PullRequestBranches;

use super::cached_review::{cached_services, pull_request};
use crate::pull_request_detail::PullRequestDetail;

/// A long title truncates inside its middle slot while the left-anchored mode
/// tabs and right-aligned branch chip stay visible and static.
#[gpui::test]
fn long_title_truncates_inside_slot_without_hiding_tabs(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let mut request = pull_request(1, "version");
    request.title =
        "feat: switch the transport to the new backend and keep settings working ".repeat(2);
    request.branches = Some(PullRequestBranches {
        head_ref: "feat/switch-transport-and-keep-settings".into(),
        base_ref: "main".into(),
        ..Default::default()
    });
    let (_, visual) = cx.add_window_view(|_, cx| {
        HeaderTestView(cx.new(|cx| {
            let mut detail = PullRequestDetail::new(services, cx);
            detail.pull_request = Some(request);
            detail
        }))
    });
    visual.simulate_resize(size(px(1000.), px(700.)));
    visual.run_until_parked();

    let tabs = visual.debug_bounds("review-header-tabs").unwrap();
    let slot = visual.debug_bounds("review-header-title-space").unwrap();
    let title = visual.debug_bounds("pull-request-title-1-line").unwrap();
    let branch = visual.debug_bounds("pull-request-branch-preview").unwrap();

    assert!(tabs.size.width > px(0.));
    assert!(tabs.right() < slot.left());
    assert!(title.right() <= slot.right());
    assert!(slot.right() < branch.left());

    // Hovering the title leaves the static slim header layout unchanged.
    visual.simulate_mouse_move(title.center(), None, Modifiers::none());
    visual.run_until_parked();
    assert_eq!(visual.debug_bounds("review-header-tabs"), Some(tabs));
}

/// Gives the detail pane the same width constraint as the real review window.
pub(super) struct HeaderTestView(pub(super) Entity<PullRequestDetail>);

impl Render for HeaderTestView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().child(self.0.clone())
    }
}

/// Clicking the pull request title opens it on GitHub and the branch chip stays visible.
#[gpui::test]
fn slim_header_opens_pull_request_on_title_click(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let services = cached_services(cx, directory.path());
    let url = "https://github.com/owner/repo/pull/1";
    let mut request = pull_request(1, "version");
    request.html_url = url.into();
    request.branches = Some(PullRequestBranches {
        head_ref: "feat/example-with-a-long-branch-name".into(),
        base_ref: "main".into(),
        ..Default::default()
    });
    let (_, visual) = cx.add_window_view(|_, cx| {
        let mut detail = PullRequestDetail::new(services, cx);
        detail.pull_request = Some(request);
        detail
    });
    visual.run_until_parked();

    let title_link = visual.debug_bounds("pull-request-title-link").unwrap();
    let branch = visual.debug_bounds("pull-request-branch-preview").unwrap();
    assert!(branch.size.width > px(0.));

    visual.simulate_click(title_link.center(), Modifiers::none());
    assert_eq!(visual.opened_url().as_deref(), Some(url));
}
