use gpui::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext};
use qd_github::PullRequest;

use super::queue_window::{QueueSetup, mine, pull_request, queue_window_from};

/// A repository name longer than a sidebar row.
const LONG_NAME: &str = "an-exceedingly-long-repository-name-that-no-sidebar-row-can-hold-whole";

/// `fork/widgets#9`: a pull request of a repository named like Mine's
/// `octo/widgets`, under another owner.
fn forked_widget() -> PullRequest {
    let mut forked = pull_request("widgets", 9, "Forked widget", "feature-g");
    forked.repo.owner = "fork".into();
    forked
}

/// Where the reference of pull request `id`'s row is drawn when it reads
/// `reads` before its author (debug selector `queue-reference-{id} {reads}`).
fn reference_bounds(
    visual: &mut VisualTestContext,
    id: u64,
    reads: &str,
) -> Option<Bounds<Pixels>> {
    // gpui looks selectors up by a `&'static str`; a test leaks a few bytes.
    let selector = format!("queue-reference-{id} {reads}").leak();
    visual.debug_bounds(selector)
}

/// Whether pull request `id`'s row reads `reads` before its author.
fn reads(visual: &mut VisualTestContext, id: u64, reads: &str) -> bool {
    reference_bounds(visual, id, reads).is_some()
}

/// Rows in the flat lists name their repository before the number: an
/// opened row `gizmos#7`; once Mine's `octo/widgets#1` is pinned, the Pinned
/// tab shows both widgets repositories, so those rows name their owners;
/// rows under a repository header keep `#1`.
#[gpui::test]
fn flat_rows_name_their_repository(cx: &mut TestAppContext) {
    // Set up: Mine (octo/widgets#1, #2) and two opened ones: octo/gizmos#7, fork/widgets#9.
    let directory = tempfile::tempdir().unwrap();
    let opened = [
        pull_request("gizmos", 7, "Old gadget", "feature-d"),
        forked_widget(),
    ];
    let (_queue, _cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            opened: &opened,
            ..QueueSetup::default()
        },
    );

    // Mine: the opened rows name their repository; no other flat row is a
    // widgets, so the fork's needs no owner. Mine's own rows stay `#1`.
    assert!(reads(&mut visual, 7, "gizmos#7"));
    assert!(reads(&mut visual, 9, "widgets#9"));
    assert!(reads(&mut visual, 1, "#1"));

    // Pinned: octo/widgets#1 is flat now beside fork/widgets#9, so both name their owner.
    let pin = visual.debug_bounds("queue-pin-1").unwrap();
    visual.simulate_click(pin.center(), Modifiers::none());
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    assert!(reads(&mut visual, 1, "octo/widgets#1"));
    assert!(reads(&mut visual, 9, "fork/widgets#9"));
    assert!(reads(&mut visual, 7, "gizmos#7"));

    // Back in Mine, the pinned #1 is under its header again, the fork's row short again.
    visual.simulate_keystrokes("cmd-1");
    visual.run_until_parked();
    assert!(reads(&mut visual, 1, "#1"));
    assert!(reads(&mut visual, 9, "widgets#9"));
}

/// A repository name too long for the row gives way, and its number stays
/// whole: as wide as the same number beside a short name.
#[gpui::test]
fn a_long_repository_name_keeps_the_number_whole(cx: &mut TestAppContext) {
    // Set up: two opened #7s, of a short and a very long repository name.
    let directory = tempfile::tempdir().unwrap();
    let short = pull_request("gizmos", 7, "Old gadget", "feature-d");
    let mut long = pull_request(LONG_NAME, 7, "Long gadget", "feature-h");
    long.id = 70;
    let (_queue, _cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            opened: &[short, long],
            ..QueueSetup::default()
        },
    );

    // Expect: the long row reads its whole name, cropped to fit its row,
    // and its number is as wide as the short one's.
    assert!(reads(&mut visual, 70, &format!("{LONG_NAME}#7")));
    let long_reference = reference_bounds(&mut visual, 70, &format!("{LONG_NAME}#7")).unwrap();
    let row = visual.debug_bounds("queue-pull-request-7").unwrap();
    assert!(long_reference.right() <= row.right());
    let short_number = visual.debug_bounds("queue-number-7").unwrap();
    let long_number = visual.debug_bounds("queue-number-70").unwrap();
    assert_eq!(long_number.size.width, short_number.size.width);
    assert!(long_number.right() <= long_reference.right());
}
