use gpui::TestAppContext;
use qd_cache::{
    DetailScrollPosition, PanelVisibility, PinnedPullRequest, PullRequestListKey, QueueTab,
    ReviewQueueViewState,
};
use qd_github::{PullRequest, PullRequestState};

use super::queue_window::{
    QueueSetup, cached_opened, cached_pinned, click, mine, opened_before, opened_ids, pinned_ids,
    pull_request, queue_window_from, refresh_with, saved_pin_rows, saved_pins, selection,
    shown_numbers, tab_counts, third_gadget,
};
use crate::review_queue::pin_toggle::MAX_PINNED;
use crate::review_queue::queue_row::QueueRow;
use crate::review_queue::read_pinned::PinnedReading;
use crate::review_queue::refresh_throttle::RefreshThrottle;
use crate::review_queue::selection_origin::SelectionOrigin;

/// A row's pin pins its pull request without selecting the row; `p` pins
/// the selected one; cmd-4 shows the Pinned tab, in pin order, with its
/// count; the pins are saved, their rows cached.
#[gpui::test]
fn pins_from_a_row_and_with_p(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            ..QueueSetup::default()
        },
    );
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0, 0]);

    // #2's pin: pinned, and #1 stays selected.
    click(&mut visual, "queue-pin-2");
    assert_eq!(pinned_ids(&queue, &mut visual), [2]);
    assert_eq!(selection(&queue, &mut visual).0, Some(1));

    // `p` pins the selected #1, after #2.
    visual.simulate_keystrokes("p");
    visual.run_until_parked();
    assert_eq!(pinned_ids(&queue, &mut visual), [2, 1]);

    // cmd-4 shows them flat, in pin order.
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    let tab = queue.read_with(&visual, |queue, _| queue.tab());
    assert_eq!(tab, QueueTab::Pinned);
    assert_eq!(shown_numbers(&queue, &mut visual), [2, 1]);
    let has_headers = queue.read_with(&visual, |queue, _| {
        queue
            .rows()
            .iter()
            .any(|row| matches!(row, QueueRow::RepoHeader(_)))
    });
    assert!(!has_headers);
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0, 2]);
    assert_eq!(cached_pinned(&cache), [2, 1]);
    assert_eq!(saved_pins(&mut visual), [2, 1]);
}

/// The Pinned tab says how to pin while nothing is; unpinning there takes
/// the row out (saved), the others keep their order; one Mine shows stays
/// in Mine, not the Opened group.
#[gpui::test]
fn unpins_from_the_tab(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let mut pinned = mine();
    pinned.reverse();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            ..QueueSetup::default()
        },
    );
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    assert_eq!(shown_numbers(&queue, &mut visual), [2, 1]);

    // #2 comes out; #1 stays.
    click(&mut visual, "queue-pin-2");
    assert_eq!(shown_numbers(&queue, &mut visual), [1]);
    assert_eq!(cached_pinned(&cache), [1]);
    assert_eq!(saved_pins(&mut visual), [1]);

    // The last one out: the hint shows, and Mine still has both.
    click(&mut visual, "queue-pin-1");
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert_eq!(rows, [QueueRow::PinnedHint]);
    assert!(visual.debug_bounds("queue-pinned-hint").is_some());
    assert_eq!(opened_ids(&queue, &mut visual), Vec::<u64>::new());
}

/// A pull request pinned from the Opened group and unpinned once no tab
/// shows it goes back on top of the Opened group (saved), so it keeps a
/// row after another one is selected; a pin not read yet just goes.
#[gpui::test]
fn unpinning_an_unshown_one_returns_it_to_opened(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let lost = PinnedPullRequest {
        id: 5,
        repo: third_gadget().repo,
        number: 5,
    };
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            opened: &opened_before(),
            pins_without_rows: &[lost],
            ..QueueSetup::default()
        },
    );

    // #8 pinned from the Opened group leaves it; selected in Pinned, then unpinned.
    click(&mut visual, "queue-pin-8");
    assert_eq!(opened_ids(&queue, &mut visual), [7]);
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    click(&mut visual, "queue-pull-request-8");
    click(&mut visual, "queue-pin-8");
    assert_eq!(pinned_ids(&queue, &mut visual), [5]);
    assert_eq!(opened_ids(&queue, &mut visual), [8, 7]);
    assert_eq!(cached_opened(&cache), [8, 7]);

    // Another selection: #8 keeps its Opened row.
    click(&mut visual, "queue-pull-request-7");
    assert_eq!(selection(&queue, &mut visual).0, Some(7));
    assert_eq!(opened_ids(&queue, &mut visual), [8, 7]);

    // The placeholder #5 unpinned: gone, not opened.
    click(&mut visual, "queue-pin-5");
    assert_eq!(pinned_ids(&queue, &mut visual), Vec::<u64>::new());
    assert_eq!(opened_ids(&queue, &mut visual), [8, 7]);
}

/// Pinning an opened pull request (its pin beside the ×) moves it from
/// the Opened group to the Pinned tab, the group's change saved too.
#[gpui::test]
fn a_pinned_opened_one_leaves_the_opened_group(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            opened: &opened_before(),
            ..QueueSetup::default()
        },
    );
    click(&mut visual, "queue-pin-8");
    assert_eq!(opened_ids(&queue, &mut visual), [7]);
    assert_eq!(pinned_ids(&queue, &mut visual), [8]);
    let cached_opened: Vec<u64> = cache
        .lock()
        .list(PullRequestListKey::OPENED)
        .unwrap()
        .iter()
        .map(|opened| opened.id)
        .collect();
    assert_eq!(cached_opened, [7]);

    // A search for it from Mine offers it in Pinned, with no "Open …" row.
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("octo/gizmos#8");
    visual.run_until_parked();
    let (rows, label) = queue.read_with(&visual, |queue, _| {
        (
            queue.rows().to_vec(),
            queue
                .tab_target(0)
                .map(crate::review_queue::tab_target::TabTarget::label),
        )
    });
    assert_eq!(rows, [QueueRow::TabTarget(0)]);
    assert_eq!(label.as_deref(), Some("Show octo/gizmos#8 in Pinned"));
}

/// A refresh keeps the pins: one Mine lists takes Mine's newer copy (no
/// request), one in no list stays as it was; both stay cached.
#[gpui::test]
fn a_refresh_keeps_pins_and_updates_a_listed_one(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned = [mine().remove(1), third_gadget()];
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            ..QueueSetup::default()
        },
    );

    // Mine now lists #2 renamed.
    let mut renamed = mine();
    renamed[1].title = "Sprocket polish, take two".into();
    refresh_with(&queue, renamed, &mut visual);
    let titles: Vec<String> = queue.read_with(&visual, |queue, _| {
        queue
            .lists()
            .pinned
            .iter()
            .map(|pinned| pinned.title.clone())
            .collect()
    });
    assert_eq!(titles, ["Sprocket polish, take two", "Third gadget"]);
    assert_eq!(cached_pinned(&cache), [2, 9]);
}

/// A merge done here shows on the pinned row and in its cached row, and a
/// refresh whose Mine still lists it open (a lagging search) keeps it merged.
#[gpui::test]
fn a_merge_here_shows_on_the_pinned_row(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned = [mine().remove(0), third_gadget()];
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            ..QueueSetup::default()
        },
    );
    let finished_at = "2026-12-01T10:00:00Z";
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Merged, finished_at, cx);
        queue.on_pull_request_finished(1, PullRequestState::Merged, finished_at, cx);
    });
    visual.run_until_parked();
    refresh_with(&queue, mine(), &mut visual);

    let states = queue.read_with(&visual, |queue, _| {
        [1, 9].map(|id| queue.lists().find_pinned(id).map(|pinned| pinned.state))
    });
    assert_eq!(states, [Some(PullRequestState::Merged); 2]);
    let cached = cache.lock().pull_request(9).unwrap().unwrap();
    assert_eq!(
        (cached.state, cached.updated_at.as_str()),
        (PullRequestState::Merged, finished_at)
    );
}

/// A pull request only the pins hold, picked in the Pinned tab, stays
/// selected across refreshes, also after `p` unpins it.
#[gpui::test]
fn a_selection_only_the_pin_holds_survives_refreshes(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned = [third_gadget()];
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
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

    // A refresh lists it nowhere: it stays.
    refresh_with(&queue, mine(), &mut visual);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(9), SelectionOrigin::Pinned)
    );

    // Unpinned with `p`: still shown, and still after the next refresh.
    visual.simulate_keystrokes("p");
    visual.run_until_parked();
    assert_eq!(pinned_ids(&queue, &mut visual), Vec::<u64>::new());
    refresh_with(&queue, mine(), &mut visual);
    assert_eq!(selection(&queue, &mut visual).0, Some(9));
}

/// A Mine pull request selected from Mine, then pinned, stays selected
/// when Mine drops it (merged elsewhere): the pin holds it.
#[gpui::test]
fn a_pinned_listed_selection_survives_leaving_the_list(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            ..QueueSetup::default()
        },
    );
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(1), SelectionOrigin::Listed)
    );
    visual.simulate_keystrokes("p");
    visual.run_until_parked();
    refresh_with(&queue, mine().split_off(1), &mut visual);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(1), SelectionOrigin::Pinned)
    );
}

/// The Pinned tab and a pinned selection saved before the relaunch come
/// back as they were.
#[gpui::test]
fn the_saved_tab_restores_as_pinned(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned = [third_gadget()];
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            view: Some(ReviewQueueViewState {
                selected_pull_request_id: Some(9),
                detail_scroll: DetailScrollPosition::default(),
                tab: QueueTab::Pinned,
                sidebar: PanelVisibility::Shown,
            }),
            ..QueueSetup::default()
        },
    );
    let tab = queue.read_with(&visual, |queue, _| queue.tab());
    assert_eq!(tab, QueueTab::Pinned);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(9), SelectionOrigin::Pinned)
    );
    assert_eq!(shown_numbers(&queue, &mut visual), [9]);
}

/// A pin whose cached row is gone shows as `owner/name#number` in its
/// place, is not selectable, and turns into its row once read.
#[gpui::test]
fn a_pin_without_a_row_is_read_into_place(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned = [third_gadget()];
    let lost = [PinnedPullRequest {
        id: 5,
        repo: third_gadget().repo,
        number: 5,
    }];
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            pins_without_rows: &lost,
            ..QueueSetup::default()
        },
    );
    visual.simulate_keystrokes("cmd-4");
    visual.run_until_parked();
    assert_eq!(shown_numbers(&queue, &mut visual), [9, 5]);
    assert!(visual.debug_bounds("queue-pin-placeholder-5").is_some());
    click(&mut visual, "queue-pin-placeholder-5");
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
    assert_eq!(cached_pinned(&cache), [9]);

    // The refresh's read of the pins brings it.
    let read = pull_request("gizmos", 5, "Fifth gadget", "feature-g");
    queue.update(&mut visual, |queue, cx| {
        queue.pinned_read.awaited = [5].into();
        queue.apply_pinned_reading(
            PinnedReading {
                pull_requests: vec![read],
                not_found: Vec::new(),
                throttle: RefreshThrottle::NotThrottled,
                error: None,
            },
            cx,
        );
    });
    visual.run_until_parked();
    let is_placeholder = queue.read_with(&visual, |queue, _| queue.lists().is_pin_placeholder(5));
    assert!(!is_placeholder);
    assert!(visual.debug_bounds("queue-pull-request-5").is_some());
    assert_eq!(cached_pinned(&cache), [9, 5]);
}

/// At the cap a pin is refused with a status line; no pin goes.
#[gpui::test]
fn a_pin_past_the_cap_is_refused(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let pinned: Vec<PullRequest> = (100..100 + u64::try_from(MAX_PINNED).unwrap())
        .map(|number| pull_request("gizmos", number, "Gadget", "feature-x"))
        .collect();
    let (queue, _, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &pinned,
            ..QueueSetup::default()
        },
    );
    visual.simulate_keystrokes("p");
    visual.run_until_parked();
    let (count, notice) = queue.read_with(&visual, |queue, _| {
        (
            queue.lists().pinned.len(),
            queue.pin_notice().map(ToString::to_string),
        )
    });
    assert_eq!(count, MAX_PINNED);
    assert_eq!(
        notice.as_deref(),
        Some("20 pull requests are pinned: unpin one first")
    );
}

/// Saved pins that do not read at launch leave pinning off for the
/// session: `p` and a row's pin are refused with a status line, and
/// nothing overwrites the saved pins or the cached pinned rows, so a later
/// launch can still read them.
#[gpui::test]
fn unreadable_saved_pins_turn_pinning_off(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window_from(
        cx,
        directory.path(),
        &QueueSetup {
            authored: &mine(),
            pinned: &[third_gadget()],
            has_damaged_pin: true,
            ..QueueSetup::default()
        },
    );
    assert_eq!(pinned_ids(&queue, &mut visual), Vec::<u64>::new());

    // `p` on the selected #1, then #2's pin: both refused, with the reason.
    visual.simulate_keystrokes("p");
    visual.run_until_parked();
    click(&mut visual, "queue-pin-2");
    let notice = queue.read_with(&visual, |queue, _| {
        queue.pin_notice().map(ToString::to_string)
    });
    assert_eq!(
        notice.as_deref(),
        Some("The saved pins could not be read: pinning is off until the next launch")
    );
    assert_eq!(pinned_ids(&queue, &mut visual), Vec::<u64>::new());

    // A merge here finds no pin to save either; nothing was written.
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(1, PullRequestState::Merged, "2026-12-01T10:00:00Z", cx);
    });
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    assert_eq!(saved_pin_rows(&directory.path().join("cache")), 2);
    assert_eq!(cached_pinned(&cache), [9]);
}
