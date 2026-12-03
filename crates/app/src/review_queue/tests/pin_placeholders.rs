use gpui::{Entity, Task, TestAppContext, VisualTestContext};
use qd_cache::{DetailScrollPosition, PinnedPullRequest, QueueTab};
use qd_github::{PullRequest, RepoRef};

use super::queue_window::{
    QueueSetup, cached_pinned, click, mine, pinned_ids, pull_request, queue_window_from,
    refresh_with, saved_pins, selection, third_gadget,
};
use crate::review_queue::ReviewQueue;
use crate::review_queue::open_target::OpenTarget;
use crate::review_queue::pull_request_opening::OpeningPullRequest;
use crate::review_queue::queue_row::QueueRow;
use crate::review_queue::queue_selection::PendingRestore;
use crate::review_queue::read_pinned::PinnedReading;
use crate::review_queue::refresh_throttle::RefreshThrottle;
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
        queue.show_tab(QueueTab::Pinned, cx);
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

/// An offline queue with gizmos#9 pinned and the pin of gizmos#5 without a
/// cached row, put back where a launch with GitHub reachable stands before
/// its first refresh ends: the saved selection gizmos#5 waiting, nothing
/// selected, the startup pick pending; `pins_being_read` is what the
/// refresh's read of the pins asks for. (Offline, the launch itself gives
/// a saved selection up at once: there is nothing to wait for.)
fn launch_waiting_for(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    pins_being_read: &[u64],
) -> (Entity<ReviewQueue>, VisualTestContext) {
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory,
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            pins_without_rows: &[lost_pin()],
            ..QueueSetup::default()
        },
    );
    queue.update(&mut visual, |queue, cx| {
        queue.set_selected(None, SelectionOrigin::Listed, None, cx);
        queue.pending_restore = Some(PendingRestore {
            pull_request_id: 5,
            detail_scroll: DetailScrollPosition::default(),
        });
        queue.startup_selection_pending = true;
        queue.pinned_read.awaited = pins_being_read.iter().copied().collect();
    });
    (queue, visual)
}

/// The read of the pins lands with `pull_requests`.
fn read_lands(
    queue: &Entity<ReviewQueue>,
    pull_requests: Vec<PullRequest>,
    visual: &mut VisualTestContext,
) {
    queue.update(visual, |queue, cx| {
        queue.apply_pinned_reading(
            PinnedReading {
                pull_requests,
                not_found: Vec::new(),
                throttle: RefreshThrottle::NotThrottled,
                error: None,
            },
            cx,
        );
    });
    visual.run_until_parked();
}

/// A saved selection that is a pin not read yet waits through the
/// refresh for the read of the pins, and is restored, as pinned, when the
/// read brings it; the startup pick never jumps to Mine meanwhile.
#[gpui::test]
fn a_saved_placeholder_selection_waits_for_the_read(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, mut visual) = launch_waiting_for(cx, directory.path(), &[5]);

    // The refresh ends with #5 in no list: still waiting, nothing picked.
    refresh_with(&queue, mine(), &mut visual);
    assert_eq!(
        selection(&queue, &mut visual),
        (None, SelectionOrigin::Listed)
    );
    let is_waiting = queue.read_with(&visual, |queue, _| queue.pending_restore.is_some());
    assert!(is_waiting);

    // The read brings it: restored.
    read_lands(
        &queue,
        vec![pull_request("gizmos", 5, "Fifth gadget", "feature-g")],
        &mut visual,
    );
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(5), SelectionOrigin::Pinned)
    );
    let tab = queue.read_with(&visual, |queue, _| queue.tab());
    assert_eq!(tab, QueueTab::Authored);
}

/// A read that does not bring the saved pin (it failed) gives the
/// selection up, and the startup pick opens Mine's first.
#[gpui::test]
fn a_read_without_the_saved_pin_falls_back_to_mine(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, mut visual) = launch_waiting_for(cx, directory.path(), &[5]);
    refresh_with(&queue, mine(), &mut visual);
    assert_eq!(selection(&queue, &mut visual).0, None);

    read_lands(&queue, Vec::new(), &mut visual);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(1), SelectionOrigin::Listed)
    );
    let is_waiting = queue.read_with(&visual, |queue, _| queue.pending_restore.is_some());
    assert!(!is_waiting);
}

/// With no read of the pins started, the refresh gives the saved pin up at
/// once for the startup pick.
#[gpui::test]
fn without_a_read_the_saved_pin_is_given_up_at_once(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, mut visual) = launch_waiting_for(cx, directory.path(), &[]);
    refresh_with(&queue, mine(), &mut visual);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(1), SelectionOrigin::Listed)
    );
}

/// Picking a pull request while the saved pin waits cancels the restore:
/// the read bringing it later changes nothing.
#[gpui::test]
fn a_choice_meanwhile_cancels_the_waiting_restore(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, mut visual) = launch_waiting_for(cx, directory.path(), &[5]);
    refresh_with(&queue, mine(), &mut visual);
    click(&mut visual, "queue-pull-request-2");
    assert_eq!(selection(&queue, &mut visual).0, Some(2));

    read_lands(
        &queue,
        vec![pull_request("gizmos", 5, "Fifth gadget", "feature-g")],
        &mut visual,
    );
    assert_eq!(selection(&queue, &mut visual).0, Some(2));
}
