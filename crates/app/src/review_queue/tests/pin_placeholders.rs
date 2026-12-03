use gpui::{Task, TestAppContext};
use qd_cache::PinnedPullRequest;
use qd_github::RepoRef;

use super::queue_window::{
    QueueSetup, cached_pinned, mine, pinned_ids, pull_request, queue_window_from, saved_pins,
    selection, third_gadget,
};
use crate::review_queue::open_target::OpenTarget;
use crate::review_queue::pull_request_opening::OpeningPullRequest;
use crate::review_queue::queue_row::QueueRow;
use crate::review_queue::selection_origin::SelectionOrigin;

/// The pin of gizmos#5 as a previous session saved it, its cached row gone
/// (as after Clear cache).
fn lost_pin() -> PinnedPullRequest {
    PinnedPullRequest {
        id: 5,
        repo: third_gadget().repo,
        number: 5,
    }
}

/// Typing the exact reference of a pin not read yet, from Mine, offers no
/// "Show … in Pinned" row but an "Open …" row; in the Pinned tab, Return
/// does not select the placeholder either.
#[gpui::test]
fn a_placeholder_pin_is_no_tab_target(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            pins_without_rows: &[lost_pin()],
            ..QueueSetup::default()
        },
    );
    assert_eq!(selection(&queue, &mut visual).0, Some(1));

    // From Mine: only the "Open …" row, which reads it.
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("octo/gizmos#5");
    visual.run_until_parked();
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert_eq!(rows, [QueueRow::OpenTarget(0)]);

    // In the Pinned tab, its placeholder row shows, and Return tries the "Open …" row.
    queue.update(&mut visual, |queue, cx| {
        queue.show_tab(qd_cache::QueueTab::Pinned, cx);
    });
    visual.run_until_parked();
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert!(rows.contains(&QueueRow::OpenTarget(0)));
    assert!(!rows.iter().any(|row| matches!(row, QueueRow::TabTarget(_))));
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    let error = queue.read_with(&visual, |queue, _| {
        queue.open_error().map(ToString::to_string)
    });
    assert_eq!(
        error.as_deref(),
        Some("Could not open octo/gizmos#5: GitHub is not connected")
    );
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
}

/// Opening a pin not read yet fetches it; the copy GitHub sends (here
/// under the repository's new name) fills the pin in at once, is selected
/// as pinned, cached and saved with its new name.
#[gpui::test]
fn opening_a_placeholder_pin_fills_it_in(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            pins_without_rows: &[lost_pin()],
            ..QueueSetup::default()
        },
    );

    // The open of octo/gizmos#5 was asked for; GitHub answers for octo/gadgets#5.
    let fetched = pull_request("gadgets", 5, "Fifth gadget", "feature-g");
    queue.update_in(&mut visual, |queue, window, cx| {
        queue.opening = Some(OpeningPullRequest {
            target: OpenTarget {
                repo: third_gadget().repo,
                number: 5,
            },
            _task: Task::ready(()),
        });
        queue.finish_opening(Ok(fetched), window, cx);
    });
    visual.run_until_parked();

    let (is_placeholder, repo) = queue.read_with(&visual, |queue, _| {
        (
            queue.lists().is_pin_placeholder(5),
            queue
                .lists()
                .find_pinned(5)
                .map(|pinned| pinned.repo.clone()),
        )
    });
    assert!(!is_placeholder);
    assert_eq!(
        repo,
        Some(RepoRef {
            owner: "octo".into(),
            name: "gadgets".into(),
        })
    );
    assert_eq!(pinned_ids(&queue, &mut visual), [9, 5]);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(5), SelectionOrigin::Pinned)
    );
    let opened = queue.read_with(&visual, |queue, _| queue.lists().opened.len());
    assert_eq!(opened, 0);
    assert_eq!(cached_pinned(&cache), [9, 5]);
    assert_eq!(saved_pins(&mut visual), [9, 5]);
}
