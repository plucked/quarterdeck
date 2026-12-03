use gpui::{Entity, Task, TestAppContext, VisualTestContext};
use qd_github::{PullRequest, PullRequestState, StackMembership};

use super::queue_window::{click, mine, queue_window, selection, third_gadget};
use crate::pull_request_detail::LayerRequest;
use crate::review_queue::ReviewQueue;
use crate::review_queue::opening_layer::OpeningLayer;
use crate::review_queue::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;

/// When the layer gizmos#9 was last read before the merge or close here.
const LAST_READ: &str = "2026-11-29T09:00:00Z";
/// When the merge or close here finished.
const FINISHED_AT: &str = "2026-12-01T10:00:00Z";
/// A version of the layer older than that finish.
const BEFORE_FINISH: &str = "2026-11-30T09:00:00Z";
/// A version newer than that finish (a reopen on GitHub).
const AFTER_FINISH: &str = "2026-12-02T08:00:00Z";

/// Gizmos#9 open, as GitHub answered at `updated_at`: a stack layer in no list.
fn layer_read_at(updated_at: &str) -> PullRequest {
    let mut read = third_gadget();
    updated_at.clone_into(&mut read.updated_at);
    read
}

/// An offline queue showing the stack layer gizmos#9 (in no list, cached
/// as read at [`LAST_READ`]), selected as a stack layer.
fn layer_selected(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    let (queue, cache, mut visual) = queue_window(cx, directory, &[]);
    let layer = cache
        .cache_pull_request_read(layer_read_at(LAST_READ))
        .unwrap();
    queue.update(&mut visual, |queue, cx| {
        queue.select_pull_request(layer, SelectionOrigin::StackLayer, cx);
    });
    visual.run_until_parked();
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(9), SelectionOrigin::StackLayer)
    );
    (queue, cache, visual)
}

/// The layer's opening from its stack row, as `open_layer` starts it: the
/// fetch itself (its GitHub request) stands in as done.
fn opening_in_flight(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) {
    queue.update(visual, |queue, _| {
        queue.opening_layer = Some(OpeningLayer::new(9, Task::ready(())));
    });
}

/// The fetch's answer: cached by the background step as `fetch_layer`
/// does, then shown by the opening.
fn land_layer_answer(
    queue: &Entity<ReviewQueue>,
    cache: &SharedCache,
    visual: &mut VisualTestContext,
    answer: PullRequest,
) {
    let cached = cache.cache_pull_request_read(answer);
    queue.update(visual, |queue, cx| {
        queue.finish_layer_opening(cached, cx);
    });
    visual.run_until_parked();
}

/// The layer's state in the selection (with its origin) and in the cached row.
fn states(
    queue: &Entity<ReviewQueue>,
    cache: &SharedCache,
    visual: &mut VisualTestContext,
) -> (
    Option<u64>,
    SelectionOrigin,
    PullRequestState,
    PullRequestState,
) {
    let (number, origin) = selection(queue, visual);
    let selected = queue.read_with(visual, |queue, _| {
        queue.selected_pull_request().unwrap().state
    });
    let cached = cache.lock().pull_request(9).unwrap().unwrap().state;
    (number, origin, selected, cached)
}

/// A layer merged here while its opening's fetch ran (the merge kept
/// running after the reviewer moved on; the fetch was asked before it
/// finished and cached before the merge was): the answer shows it merged,
/// with its newer title, and the cached row stays merged.
#[gpui::test]
fn a_layer_fetch_landing_after_a_merge_here_keeps_it_merged(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = layer_selected(cx, directory.path());

    // The reviewer moves on to widgets#1, then opens the layer again from its stack row.
    click(&mut visual, "queue-pull-request-1");
    opening_in_flight(&queue, &mut visual);

    // The fetch caches its open answer, then the merge finishes, then the answer lands.
    let mut answer = layer_read_at(BEFORE_FINISH);
    answer.title = "Renamed before the merge".into();
    let cached = cache.cache_pull_request_read(answer);
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    queue.update(&mut visual, |queue, cx| {
        queue.finish_layer_opening(cached, cx);
    });
    visual.run_until_parked();

    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Merged,
            PullRequestState::Merged
        )
    );
    let title = queue.read_with(&visual, |queue, _| {
        queue.selected_pull_request().unwrap().title.clone()
    });
    assert_eq!(title, "Renamed before the merge");
}

/// A layer closed here, opened again later from its stack row while
/// GitHub still answers it open from before the close: it opens closed and
/// its cached row stays closed; a newer open answer (a reopen) is taken.
#[gpui::test]
fn a_lagging_layer_fetch_keeps_a_close_here_until_a_newer_reopen(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = layer_selected(cx, directory.path());
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Closed, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // Moved on, then opened again: the answer is from before the close.
    click(&mut visual, "queue-pull-request-1");
    opening_in_flight(&queue, &mut visual);
    land_layer_answer(&queue, &cache, &mut visual, layer_read_at(BEFORE_FINISH));
    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Closed,
            PullRequestState::Closed
        )
    );

    // Reopened on GitHub later: the newer answer is taken.
    click(&mut visual, "queue-pull-request-1");
    opening_in_flight(&queue, &mut visual);
    land_layer_answer(&queue, &cache, &mut visual, layer_read_at(AFTER_FINISH));
    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Open,
            PullRequestState::Open
        )
    );
}

/// An offline queue showing the stack layer gizmos#9 selected as a stack
/// layer, with no cached row (never cached, or removed by the cache's
/// cleanup), so a merge or close here has no row to be recorded on.
fn uncached_layer_selected(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    let (queue, cache, mut visual) = queue_window(cx, directory, &[]);
    queue.update(&mut visual, |queue, cx| {
        queue.select_pull_request(layer_read_at(LAST_READ), SelectionOrigin::StackLayer, cx);
    });
    visual.run_until_parked();
    assert!(cache.lock().pull_request(9).unwrap().is_none());
    (queue, cache, visual)
}

/// A layer merged here without a cached row, then left and opened again
/// from its stack row while GitHub still answers it open: it opens merged
/// and is cached merged. Without a row, the merge is known from the
/// session's record of finishes alone.
#[gpui::test]
fn a_finish_without_a_cached_row_outlives_a_lagging_layer_fetch(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = uncached_layer_selected(cx, directory.path());

    // Merged here; the reviewer moves on, then opens the layer again.
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    assert!(cache.lock().pull_request(9).unwrap().is_none());
    click(&mut visual, "queue-pull-request-1");
    opening_in_flight(&queue, &mut visual);

    // The fetch's answer, from before the merge, is cached and lands.
    land_layer_answer(&queue, &cache, &mut visual, layer_read_at(BEFORE_FINISH));
    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Merged,
            PullRequestState::Merged
        )
    );
}

/// A layer opening replaced by a second one (another click on the layer's
/// row) while a close here finishes: the close is not lost with the first
/// opening, so the second one's lagging answer keeps it closed.
#[gpui::test]
fn a_replaced_layer_opening_keeps_a_close_here(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = uncached_layer_selected(cx, directory.path());

    // Moved on; the first opening runs when the close finishes, then a second replaces it.
    click(&mut visual, "queue-pull-request-1");
    opening_in_flight(&queue, &mut visual);
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Closed, FINISHED_AT, cx);
    });
    visual.run_until_parked();
    opening_in_flight(&queue, &mut visual);

    // The second opening's answer, from before the close, lands.
    land_layer_answer(&queue, &cache, &mut visual, layer_read_at(BEFORE_FINISH));
    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Closed,
            PullRequestState::Closed
        )
    );
}

/// The layer request the detail sends for gizmos#9.
fn layer_request() -> LayerRequest {
    LayerRequest {
        repo: third_gadget().repo,
        number: 9,
        membership: StackMembership {
            number: 4,
            position: 2,
            size: 3,
            base_ref: "main".into(),
        },
    }
}

/// `open_layer` as far as it runs offline: a listed layer is selected from
/// its list; one in no list says it needs GitHub. The opening it starts with
/// a client runs its fetch on the background executor and lands it in
/// `finish_layer_opening`: here a stand-in fetch, caching like `fetch_layer`,
/// whose answer is from before a merge done here; the layer opens merged.
#[gpui::test]
fn opening_a_layer_runs_its_fetch_into_the_selection(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = uncached_layer_selected(cx, directory.path());
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Merged, FINISHED_AT, cx);
    });
    visual.run_until_parked();

    // A listed layer: selected from its list, no fetch.
    let mut listed = layer_request();
    listed.repo = mine()[1].repo.clone();
    listed.number = 2;
    queue.update(&mut visual, |queue, cx| queue.open_layer(&listed, cx));
    visual.run_until_parked();
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(2), SelectionOrigin::Listed)
    );

    // In no list, offline: it says why, and starts nothing.
    queue.update(&mut visual, |queue, cx| {
        queue.open_layer(&layer_request(), cx);
    });
    visual.run_until_parked();
    let (opening, error) = queue.read_with(&visual, |queue, _| {
        (
            queue.opening_layer(),
            queue.layer_error().map(ToString::to_string),
        )
    });
    assert_eq!(opening, None);
    assert_eq!(
        error.as_deref(),
        Some("Opening a layer that is in no list needs GitHub.")
    );

    // With a client: the fetch runs and its lagging answer lands merged.
    let fetch_cache = cache.clone();
    queue.update(&mut visual, |queue, cx| {
        queue.start_layer_opening(
            9,
            move || fetch_cache.cache_pull_request_read(layer_read_at(BEFORE_FINISH)),
            cx,
        );
        assert_eq!(queue.opening_layer(), Some(9));
    });
    visual.run_until_parked();
    assert_eq!(
        states(&queue, &cache, &mut visual),
        (
            Some(9),
            SelectionOrigin::StackLayer,
            PullRequestState::Merged,
            PullRequestState::Merged
        )
    );
    let opening = queue.read_with(&visual, |queue, _| queue.opening_layer());
    assert_eq!(opening, None);
}
