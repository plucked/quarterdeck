use std::time::{Duration, Instant};

use gpui::{Entity, TestAppContext, VisualTestContext};
use qd_cache::PinnedPullRequest;
use qd_github::{PullRequest, PullRequestState};

use super::queue_window::{QueueSetup, click, mine, queue_window_from, selection, third_gadget};
use crate::review_queue::ReviewQueue;
use crate::review_queue::github_access::GitHubAccess;
use crate::review_queue::pinned_reread::PinnedReread;
use crate::review_queue::read_pinned::PinnedReading;
use crate::review_queue::refresh_outcome::RefreshOutcome;
use crate::review_queue::refresh_status::RefreshStatus;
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
        not_found: Vec::new(),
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
        queue.pinned_read.awaited = [9].into();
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
        queue.pinned_read.awaited = [9].into();
        queue.apply_pinned_reading(reading(vec![read_at(BEFORE_FINISH)]), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Closed; 3]
    );

    // Reopened on GitHub later: the newer copy is taken.
    queue.update(&mut visual, |queue, cx| {
        queue.pinned_read.awaited = [9].into();
        queue.apply_pinned_reading(reading(vec![read_at(AFTER_FINISH)]), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Open; 3]
    );
}

/// A pin whose cached row is gone (a placeholder) closed here, then read
/// by a later read of the pins whose answer is from before the close: it
/// stays closed in its row, the selection and the cached row.
#[gpui::test]
fn a_pin_without_a_cached_row_keeps_a_close_here(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pins_without_rows: &[PinnedPullRequest {
                id: 9,
                repo: third_gadget().repo,
                number: 9,
            }],
            ..QueueSetup::default()
        },
    );
    assert!(cache.lock().pull_request(9).unwrap().is_none());

    // Shown (as a stack layer would show it), closed here: no row to record the close on.
    queue.update(&mut visual, |queue, cx| {
        queue.select_pull_request(read_at(BEFORE_FINISH), SelectionOrigin::Pinned, cx);
        queue.on_pull_request_finished(9, PullRequestState::Closed, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // The next read of the pins brings it open, from before the close.
    queue.update(&mut visual, |queue, cx| {
        queue.pinned_read.awaited = [9].into();
        queue.apply_pinned_reading(reading(vec![read_at(BEFORE_FINISH)]), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Closed; 3]
    );
}

/// Whether a refresh ran since the status was set to idle: offline, a
/// refresh says at once that GitHub is not reachable.
fn has_refreshed(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> bool {
    queue.read_with(visual, |queue, _| {
        matches!(queue.refresh_status, RefreshStatus::Failed(_))
    })
}

/// GitHub throttling the read of the pins holds the timed refresh armed
/// before it (5 min after the last refresh) until the end of the wait it
/// named (30 min); then it runs.
#[gpui::test]
fn a_throttled_read_of_the_pins_moves_the_timed_refresh(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            ..QueueSetup::default()
        },
    );

    // A refresh just finished and armed the next one; its read of the pins is in flight.
    queue.update(&mut visual, |queue, cx| {
        queue.refresh_status = RefreshStatus::Idle;
        queue.refresh_schedule.record_finished(Instant::now());
        queue.schedule_next_refresh(cx);
        queue.pinned_read.awaited = [9].into();
    });

    // GitHub throttles the read, asking for 30 minutes.
    queue.update(&mut visual, |queue, cx| {
        queue.apply_pinned_reading(
            PinnedReading {
                pull_requests: Vec::new(),
                not_found: Vec::new(),
                throttle: RefreshThrottle::Throttled {
                    named_wait: Some(Duration::from_mins(30)),
                },
                error: Some("octo/gizmos#9: slow down".into()),
            },
            cx,
        );
    });

    // Past the 5 minutes: nothing ran. Past the 30: the timed refresh ran.
    visual.executor().advance_clock(Duration::from_mins(6));
    visual.run_until_parked();
    assert!(!has_refreshed(&queue, &mut visual));
    visual.executor().advance_clock(Duration::from_mins(25));
    visual.run_until_parked();
    assert!(has_refreshed(&queue, &mut visual));
}

/// The ids of the pins a successful refresh with a client would read now.
fn pins_to_read(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> Vec<u64> {
    queue.read_with(visual, |queue, _| {
        PinnedReread::targets(
            GitHubAccess::Client,
            RefreshOutcome::Succeeded,
            &queue.fetched,
            &queue.pinned_read.not_found,
        )
        .iter()
        .map(|target| target.id)
        .collect()
    })
}

/// Pins GitHub answers 404 or 410 for are no longer read and say so on
/// their rows (a quiet mark on one with data, "Not found on GitHub" in
/// place of when a placeholder is read); a refresh by hand (cmd-r) reads
/// them again.
#[gpui::test]
fn a_pin_github_does_not_find_stops_being_read(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let lost = PinnedPullRequest {
        id: 5,
        repo: third_gadget().repo,
        number: 5,
    };
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            pins_without_rows: &[lost],
            ..QueueSetup::default()
        },
    );
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    assert_eq!(pins_to_read(&queue, &mut visual), [9, 5]);
    assert!(
        visual
            .debug_bounds("queue-pin-note-5 Read again at the next refresh")
            .is_some()
    );

    // The read of both answers 404 / 410.
    queue.update(&mut visual, |queue, cx| {
        queue.pinned_read.awaited = [9, 5].into();
        queue.apply_pinned_reading(
            PinnedReading {
                pull_requests: Vec::new(),
                not_found: vec![9, 5],
                throttle: RefreshThrottle::NotThrottled,
                error: Some("octo/gizmos#9: GitHub API returned 404".into()),
            },
            cx,
        );
    });
    visual.run_until_parked();
    assert_eq!(pins_to_read(&queue, &mut visual), Vec::<u64>::new());
    assert!(visual.debug_bounds("queue-pin-not-found-9").is_some());
    assert!(
        visual
            .debug_bounds("queue-pin-note-5 Not found on GitHub")
            .is_some()
    );

    // A refresh by hand reads them again; the rows no longer say so.
    visual.simulate_keystrokes("cmd-r");
    visual.run_until_parked();
    assert_eq!(pins_to_read(&queue, &mut visual), [9, 5]);
    assert!(visual.debug_bounds("queue-pin-not-found-9").is_none());
}
