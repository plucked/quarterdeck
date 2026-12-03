use gpui::{Entity, Task, TestAppContext, VisualTestContext};
use qd_github::{PullRequest, PullRequestState};

use super::queue_window::{QueueSetup, click, mine, queue_window_from, selection, third_gadget};
use crate::review_queue::ReviewQueue;
use crate::review_queue::open_target::OpenTarget;
use crate::review_queue::pull_request_opening::OpeningPullRequest;
use crate::review_queue::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;

/// When gizmos#9 was last read before the merge or close here.
const LAST_READ: &str = "2026-11-29T09:00:00Z";
/// When the merge or close here finished.
const FINISHED_AT: &str = "2026-12-01T10:00:00Z";
/// A version of the pull request older than that finish.
const BEFORE_FINISH: &str = "2026-11-30T09:00:00Z";
/// A version newer than that finish (a reopen on GitHub).
const AFTER_FINISH: &str = "2026-12-02T08:00:00Z";

/// An offline queue with gizmos#9 (open, last read at [`LAST_READ`]) in
/// the Opened group, selected there.
fn opened_and_selected(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory,
        &QueueSetup {
            authored: &mine(),
            opened: &[read_at(LAST_READ)],
            ..QueueSetup::default()
        },
    );
    click(&mut visual, "queue-pull-request-9");
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(9), SelectionOrigin::Opened)
    );
    (queue, cache, visual)
}

/// Gizmos#9 open as GitHub answered at `updated_at`.
fn read_at(updated_at: &str) -> PullRequest {
    let mut read = third_gadget();
    updated_at.clone_into(&mut read.updated_at);
    read
}

/// Gizmos#9's state in the Opened row, the selection and the cached row.
fn states(
    queue: &Entity<ReviewQueue>,
    cache: &SharedCache,
    visual: &mut VisualTestContext,
) -> [PullRequestState; 3] {
    let (opened, selected) = queue.read_with(visual, |queue, _| {
        (
            queue.lists().find_opened(9).unwrap().state,
            queue.selected_pull_request().unwrap().state,
        )
    });
    [
        opened,
        selected,
        cache.lock().pull_request(9).unwrap().unwrap().state,
    ]
}

/// A re-read of an opened pull request asked before a merge here lands
/// after it: the merge drops the read, so none of its answer is taken and
/// the merge stays on the Opened row, the selection and the cached row.
#[gpui::test]
fn a_reread_landing_after_a_merge_here_keeps_it_merged(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = opened_and_selected(cx, directory.path());

    // The re-read of #9 is in flight when the merge finishes; the merge drops it.
    queue.update(&mut visual, |queue, cx| {
        queue.opened_read.awaited = Some(9);
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    let awaited = queue.read_with(&visual, |queue, _| queue.opened_read.awaited);
    assert_eq!(awaited, None);

    // Its open answer, from before the merge, lands.
    let mut answer = read_at(BEFORE_FINISH);
    answer.title = "Renamed before the merge".into();
    queue.update(&mut visual, |queue, cx| {
        queue.apply_refetched_opened(Ok(answer), cx);
    });
    visual.run_until_parked();

    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Merged; 3]
    );
    let title = queue.read_with(&visual, |queue, _| {
        queue.lists().find_opened(9).unwrap().title.clone()
    });
    assert_eq!(title, "Third gadget");
}

/// A re-read of an opened pull request closed here, asked after the close,
/// whose answer still has it open from before the close keeps it closed
/// everywhere, the cached row too; a newer open answer (a reopen) is taken.
#[gpui::test]
fn a_lagging_reread_keeps_a_close_here_until_a_newer_reopen(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = opened_and_selected(cx, directory.path());
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Closed, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // A later re-read; GitHub's answer still has it open, from before the close.
    queue.update(&mut visual, |queue, cx| {
        queue.opened_read.awaited = Some(9);
        queue.apply_refetched_opened(Ok(read_at(BEFORE_FINISH)), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Closed; 3]
    );

    // Reopened on GitHub later: the newer answer is taken.
    queue.update(&mut visual, |queue, cx| {
        queue.opened_read.awaited = Some(9);
        queue.apply_refetched_opened(Ok(read_at(AFTER_FINISH)), cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Open; 3]
    );
}

/// Opening by number a pull request merged here while the fetch ran (it
/// was removed from the Opened group, the detail still showing it): the
/// answer, from before the merge, goes back into the Opened group merged,
/// with its newer title; the selection and the cached row stay merged.
#[gpui::test]
fn an_opening_landing_after_a_merge_here_keeps_it_merged(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = opened_and_selected(cx, directory.path());

    // #9 leaves the Opened group (still shown); it is opened by number again, and merged meanwhile.
    queue.update(&mut visual, |queue, cx| {
        queue.remove_opened(9, cx);
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // The fetch's open answer, from before the merge, lands.
    let mut answer = read_at(BEFORE_FINISH);
    answer.title = "Renamed before the merge".into();
    queue.update_in(&mut visual, |queue, window, cx| {
        queue.opening = Some(OpeningPullRequest {
            target: OpenTarget {
                repo: third_gadget().repo,
                number: 9,
            },
            _task: Task::ready(()),
        });
        queue.finish_opening(Ok(answer), window, cx);
    });
    visual.run_until_parked();

    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Merged; 3]
    );
    let title = queue.read_with(&visual, |queue, _| {
        queue.lists().find_opened(9).unwrap().title.clone()
    });
    assert_eq!(title, "Renamed before the merge");
}

/// A pull request merged here while it showed as a stack layer without a
/// cached row, left, then opened by number while GitHub still answers it
/// open: it goes into the Opened group merged, the selection and the
/// cached row too. Nothing in memory or the cache held the merge: the
/// session's record of finishes does.
#[gpui::test]
fn an_opening_after_a_finish_without_a_cached_row_keeps_it_merged(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            ..QueueSetup::default()
        },
    );

    // #9 shown as a stack layer, never cached, merged here; the reviewer moves on.
    queue.update(&mut visual, |queue, cx| {
        queue.select_pull_request(read_at(LAST_READ), SelectionOrigin::StackLayer, cx);
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    assert!(cache.lock().pull_request(9).unwrap().is_none());
    click(&mut visual, "queue-pull-request-1");

    // Opened by number: the fetch caches its answer from before the merge, which then lands.
    let cached = cache.cache_pull_request_read(read_at(BEFORE_FINISH));
    queue.update_in(&mut visual, |queue, window, cx| {
        queue.opening = Some(OpeningPullRequest {
            target: OpenTarget {
                repo: third_gadget().repo,
                number: 9,
            },
            _task: Task::ready(()),
        });
        queue.finish_opening(cached, window, cx);
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        [PullRequestState::Merged; 3]
    );
}
