use gpui::{Entity, TestAppContext, VisualTestContext};
use qd_github::{PullRequest, PullRequestState};

use super::queue_window::{QueueSetup, click, mine, queue_window_from, selection, third_gadget};
use crate::review_queue::ReviewQueue;
use crate::review_queue::read_pinned::PinnedReading;
use crate::review_queue::refresh_throttle::RefreshThrottle;
use crate::review_queue::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;

/// When the merge or close here finished.
const FINISHED_AT: &str = "2026-12-01T10:00:00Z";
/// A version of the pull request older than that finish.
const BEFORE_FINISH: &str = "2026-11-30T09:00:00Z";
/// A version newer than that finish (a reopen on GitHub).
const AFTER_FINISH: &str = "2026-12-02T08:00:00Z";

/// An offline queue with gizmos#9 pinned (in no list), selected from the
/// Pinned tab.
fn pinned_and_selected(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory,
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            ..QueueSetup::default()
        },
    );
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    click(&mut visual, "queue-pull-request-9");
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(9), SelectionOrigin::Pinned)
    );
    (queue, cache, visual)
}

/// Gizmos#9 open as GitHub answered at `updated_at`.
fn read_at(updated_at: &str) -> PullRequest {
    let mut read = third_gadget();
    updated_at.clone_into(&mut read.updated_at);
    read
}

/// What reading the pins brought: `pull_requests`, no throttle, no error.
fn reading(pull_requests: Vec<PullRequest>) -> PinnedReading {
    PinnedReading {
        pull_requests,
        throttle: RefreshThrottle::NotThrottled,
        error: None,
    }
}

/// Gizmos#9's state in the pinned row, the selection and the cached row.
fn states(
    queue: &Entity<ReviewQueue>,
    cache: &SharedCache,
    visual: &mut VisualTestContext,
) -> [PullRequestState; 3] {
    let (pinned, selected) = queue.read_with(visual, |queue, _| {
        (
            queue.lists().find_pinned(9).unwrap().state,
            queue.selected_pull_request().unwrap().state,
        )
    });
    [
        pinned,
        selected,
        cache.lock().pull_request(9).unwrap().unwrap().state,
    ]
}

/// A read of the pins asked before a merge here lands after it: nothing
/// of its answer for that pull request is taken, so the merge stays on the
/// pinned row, the selection and the cached row.
#[gpui::test]
fn a_read_landing_after_a_merge_here_keeps_it_merged(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = pinned_and_selected(cx, directory.path());

    // The read of #9 is in flight when the merge finishes; then its open answer lands.
    queue.update(&mut visual, |queue, cx| {
        queue.pins_being_read = [9].into();
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    let mut answer = read_at(BEFORE_FINISH);
    answer.title = "Renamed before the merge".into();
    queue.update(&mut visual, |queue, cx| {
        queue.apply_pinned_reading(reading(vec![answer]), cx);
    });
    visual.run_until_parked();

    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Merged; 3]
    );
    // The merge took #9 out of the read: none of its answer is taken.
    let title = queue.read_with(&visual, |queue, _| {
        queue.lists().find_pinned(9).unwrap().title.clone()
    });
    assert_eq!(title, "Third gadget");
}

/// A read of a pin closed here that started after the close (closed pins
/// are read) and brings an older open copy keeps it closed everywhere,
/// the cached row too; a newer open copy (a reopen) is taken.
#[gpui::test]
fn a_lagging_read_keeps_a_close_here_until_a_newer_reopen(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = pinned_and_selected(cx, directory.path());
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Closed, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // The next refresh reads it; GitHub's answer still has it open, from before the close.
    queue.update(&mut visual, |queue, cx| {
        queue.pins_being_read = [9].into();
        queue.apply_pinned_reading(reading(vec![read_at(BEFORE_FINISH)]), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Closed; 3]
    );

    // Reopened on GitHub later: the newer copy is taken.
    queue.update(&mut visual, |queue, cx| {
        queue.pins_being_read = [9].into();
        queue.apply_pinned_reading(reading(vec![read_at(AFTER_FINISH)]), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Open; 3]
    );
}
