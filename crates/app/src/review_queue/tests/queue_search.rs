use std::collections::HashMap;

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use qd_cache::{BranchSide, HiddenBranchRule, PullRequestListKey, QueueTab};
use qd_github::{PullRequest, PullRequestState, RepoRef};

use super::queue_window::{
    cached_opened, field_text, mine, opened_before, opened_ids, pull_request, queue_window,
    queue_window_with, selection, shown_numbers, tab_counts,
};
use crate::app_settings::AppSettings;
use crate::review_queue::fetch_queue_lists::{DetailsByNumber, FetchedOthers, OwnLists};
use crate::review_queue::queue_row::QueueRow;
use crate::review_queue::refresh_throttle::RefreshThrottle;
use crate::review_queue::refreshed_version::RefreshedVersion;
use crate::review_queue::restore_phase::RestorePhase;
use crate::review_queue::selection_origin::SelectionOrigin;

/// Typing in the search field (after cmd-k put the keys there) narrows the
/// rows and the tab counts, leaves the selection and the detail as they
/// were, and clearing the field shows everything again.
#[gpui::test]
fn typing_narrows_rows_and_counts_but_not_the_selection(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());

    // Launch selected Mine's first; every row shows.
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 8, 1, 2]);
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0, 0]);

    // Typing goes nowhere until cmd-k focuses the field (a word without
    // the queue's single keys, which would act on the review).
    visual.simulate_input("widget");
    assert_eq!(field_text(&queue, &mut visual), "");
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("sprocket");
    visual.run_until_parked();

    // Only the match shows; the counts say which tab has it; the selection stays.
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);
    assert_eq!(tab_counts(&queue, &mut visual), [1, 0, 0, 0]);
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
    assert!(visual.debug_bounds("pull-request-title-1-line").is_some());

    // A word of other tabs moves the counts there; the opened one matches too.
    visual.simulate_keystrokes("cmd-a backspace");
    visual.simulate_input("gadget");
    visual.run_until_parked();
    assert_eq!(tab_counts(&queue, &mut visual), [1, 1, 0, 0]);
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 8, 1]);
}

/// Escape clears a typed query (everything shows again); on an empty
/// field it hands the keys back to the queue.
#[gpui::test]
fn escape_clears_then_leaves_the_field(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("sprocket");
    visual.run_until_parked();

    // The first Escape clears the query.
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert_eq!(field_text(&queue, &mut visual), "");
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0, 0]);

    // The second leaves the field: typing no longer reaches it.
    visual.simulate_keystrokes("escape");
    visual.simulate_input("gadget");
    visual.run_until_parked();
    assert_eq!(field_text(&queue, &mut visual), "");
}

/// Return selects the first matching row and hands the keys back to the
/// queue, so a single key acts on the review instead of typing; the query stays.
#[gpui::test]
fn return_selects_the_first_match_and_leaves_the_field(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("sprocket");
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(2), SelectionOrigin::Listed)
    );

    // `v` is the queue's key now (mark viewed), not a letter of the query.
    visual.simulate_keystrokes("v");
    visual.run_until_parked();
    assert_eq!(field_text(&queue, &mut visual), "sprocket");
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);
}

/// A reference no tab shows offers an "Open …" row, with no "no matches"
/// note under it; Return tries it, and offline the sidebar says GitHub is
/// not connected, until the query changes.
#[gpui::test]
fn unknown_reference_offers_an_open_row(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("<https://github.com/octo/gizmos/pull/9/files>.");
    visual.run_until_parked();

    // The row alone: it is something to show.
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert_eq!(rows, [QueueRow::OpenTarget(0)]);
    assert!(visual.debug_bounds("queue-open-target-0").is_some());

    // Return tries to open it; without GitHub it cannot.
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    let error = || {
        queue.read_with(&visual, |queue, _| {
            queue.open_error().map(ToString::to_string)
        })
    };
    assert_eq!(
        error().as_deref(),
        Some("Could not open octo/gizmos#9: GitHub is not connected")
    );
    assert_eq!(selection(&queue, &mut visual).0, Some(1));

    // Changing the query clears the failure; a query with nothing to show says so.
    visual.simulate_keystrokes("cmd-a backspace");
    visual.simulate_input("nothing-like-it");
    visual.run_until_parked();
    let error = queue.read_with(&visual, |queue, _| queue.open_error().cloned());
    assert_eq!(error, None);
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert_eq!(rows, [QueueRow::NoMatches]);
}

/// The Opened group shows atop the tab: clicking a row selects it as
/// opened; the middle row's × takes that one out (saved) without its row
/// seeing the click, and the selected one stays.
#[gpui::test]
fn opened_group_selects_and_removes(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let mut opened = opened_before();
    opened.push(pull_request("gizmos", 9, "Third gadget", "feature-f"));
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened);
    assert!(visual.debug_bounds("queue-opened-header").is_some());
    let row_clicks = |visual: &mut VisualTestContext| {
        queue.read_with(visual, |queue, _| queue.opened_row_clicks)
    };

    // A click selects #7 as opened.
    let row = visual.debug_bounds("queue-pull-request-7").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(7), SelectionOrigin::Opened)
    );
    assert_eq!(row_clicks(&mut visual), 1);

    // The middle row's (#8's) × removes #8 from the group and the cache; its row sees no click.
    let remove = visual.debug_bounds("opened-remove-8").unwrap();
    visual.simulate_click(remove.center(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(row_clicks(&mut visual), 1);
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 9, 1, 2]);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(7), SelectionOrigin::Opened)
    );
    assert_eq!(cached_opened(&cache), [7, 9]);

    // Removing the selected one leaves it in the detail; the others stay.
    let remove = visual.debug_bounds("opened-remove-7").unwrap();
    visual.simulate_click(remove.center(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(shown_numbers(&queue, &mut visual), [9, 1, 2]);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(7), SelectionOrigin::Opened)
    );
    assert_eq!(row_clicks(&mut visual), 1);
    assert_eq!(cached_opened(&cache), [9]);
}

/// Replacing the lists (here by changing the hidden branch rules, the
/// path a refresh takes too) keeps the Opened group, a hiding rule
/// included, and drops from it only one a tab now shows; the drop is saved.
#[gpui::test]
fn replacing_the_lists_keeps_opened_and_drops_shown(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    // Opened: the merged #7 and widgets#2, which Mine shows too.
    let mut opened = opened_before();
    opened.truncate(1);
    opened.push(pull_request("widgets", 2, "Sprocket polish", "feature-b"));
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened);
    assert_eq!(opened_ids(&queue, &mut visual), [7, 2]);

    // A rule hiding #7's branch: the lists are replaced.
    visual.update(|_, app| {
        AppSettings::set_hidden_branch_rules(
            app,
            vec![HiddenBranchRule {
                pattern: "feature-d".into(),
                side: BranchSide::Either,
            }],
        );
    });
    visual.run_until_parked();

    // #7 stays (rules leave opened ones), #2 has its row in Mine and leaves; saved.
    assert_eq!(opened_ids(&queue, &mut visual), [7]);
    assert_eq!(cached_opened(&cache), [7]);
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 1, 2]);
}

/// A typed query cancels the pending startup pick, so it cannot switch
/// tabs under someone searching.
#[gpui::test]
fn typing_a_query_cancels_the_startup_pick(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    // As if the first refresh had not settled the launch yet.
    queue.update(&mut visual, |queue, _| {
        queue.startup_selection_pending = true;
    });
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("gadget");
    visual.run_until_parked();
    let pending = queue.read_with(&visual, |queue, _| queue.startup_selection_pending);
    assert!(!pending);
}

/// The startup pick takes Mine's first pull request of the whole list,
/// whatever a query narrows on screen (here "sprocket" shows only #2).
#[gpui::test]
fn startup_pick_ignores_the_query(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());

    // Nothing selected, a query narrowing Mine, the pick still pending.
    queue.update(&mut visual, |queue, cx| {
        queue.set_selected(None, SelectionOrigin::Listed, None, cx);
        queue.search.set_query("sprocket");
        queue.update_search();
        queue.rebuild_rows();
        queue.startup_selection_pending = true;
    });
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);

    // The first refresh settles the launch with Mine's first: #1.
    queue.update(&mut visual, |queue, cx| {
        queue.select_startup_default(RestorePhase::Refreshed, cx);
    });
    visual.run_until_parked();
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
}

/// `#3` typed in Mine, where To review shows gears#3 and Mine nothing with
/// that number: a "Show … in To review" row tops the "Open …" rows of the
/// other repositories, and Return switches to To review and selects #3.
#[gpui::test]
fn return_on_a_number_goes_to_its_tab(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("#3");
    visual.run_until_parked();

    // The row says what Return will do, above the Open rows.
    let rows = queue.read_with(&visual, |queue, _| queue.rows().to_vec());
    assert_eq!(rows[0], QueueRow::TabTarget(0));
    assert!(rows.contains(&QueueRow::OpenTarget(0)));
    assert!(visual.debug_bounds("queue-tab-target-0").is_some());

    // Return goes there.
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    let tab = queue.read_with(&visual, |queue, _| queue.tab());
    assert_eq!(tab, QueueTab::ReviewRequested);
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(3), SelectionOrigin::Listed)
    );
}

/// A pull request merged here keeps saying so when the refresh that
/// follows still lists it open (GitHub's search index lags), even with a
/// copy newer than the finish time (`version` sorts after it): merged is
/// final, in the selection and the cached row, also after the refresh's
/// own cache write.
#[gpui::test]
fn a_lagging_refresh_does_not_undo_a_merge(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened_before());
    assert_eq!(selection(&queue, &mut visual).0, Some(1));

    // Merged here.
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(1, PullRequestState::Merged, "2026-12-01T10:00:00Z", cx);
    });
    visual.run_until_parked();

    // The refresh still lists #1 open in Mine (GitHub's raw copy), and caches it so.
    queue.update(&mut visual, |queue, cx| {
        queue.show_own_lists(
            OwnLists {
                authored: mine(),
                review_requested: vec![pull_request("gears", 3, "Gadget tray", "feature-c")],
                reviewed: Vec::new(),
                details: DetailsByNumber::default(),
                details_error: None,
            },
            cx,
        );
    });
    cache
        .lock()
        .replace_list(
            PullRequestListKey::AUTHORED,
            &[
                pull_request("widgets", 1, "Gadget cache", "feature-a"),
                pull_request("widgets", 2, "Sprocket polish", "feature-b"),
            ],
        )
        .unwrap();
    visual.run_until_parked();
    // The selection, Mine's row and the cached row say merged; the refresh
    // brought no newer version, so the shown commits are still re-checked.
    let (selected, row, version) = queue.read_with(&visual, |queue, _| {
        (
            queue.selected_pull_request().map(|selected| selected.state),
            queue.lists().authored[0].state,
            queue.refreshed_version,
        )
    });
    assert_eq!(selected, Some(PullRequestState::Merged));
    assert_eq!(row, PullRequestState::Merged);
    assert_eq!(version, RefreshedVersion::Unchanged);
    assert_eq!(
        cache
            .lock()
            .pull_request(1)
            .unwrap()
            .map(|cached| cached.state),
        Some(PullRequestState::Merged)
    );
}

/// A merge that finishes after another pull request was picked still
/// records itself by id: the Opened copy and the cached row are merged,
/// with the finish time; the selection stays where the user went.
#[gpui::test]
fn a_finish_after_another_selection_is_recorded(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let mut opened = opened_before();
    opened.push(pull_request("gizmos", 9, "Third gadget", "feature-f"));
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened);

    // #9 is picked (its merge starts), then #2.
    let row = visual.debug_bounds("queue-pull-request-9").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();
    let row = visual.debug_bounds("queue-pull-request-2").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(selection(&queue, &mut visual).0, Some(2));

    // The merge of #9 finishes.
    let finished_at = "2026-12-01T10:00:00Z";
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Merged, finished_at, cx);
    });
    visual.run_until_parked();
    let opened_copy = queue.read_with(&visual, |queue, _| {
        queue
            .lists()
            .find_opened(9)
            .map(|opened| (opened.state, opened.updated_at.clone()))
    });
    assert_eq!(
        opened_copy,
        Some((PullRequestState::Merged, finished_at.to_owned()))
    );
    let cached = cache.lock().pull_request(9).unwrap().unwrap();
    assert_eq!(
        (cached.state, cached.updated_at.as_str()),
        (PullRequestState::Merged, finished_at)
    );
    assert_eq!(cached_opened(&cache), [7, 8, 9]);
    assert_eq!(selection(&queue, &mut visual).0, Some(2));
}

/// A direct re-read of an opened pull request may reopen it: a closed one
/// read back open, newer than the close (a reopen on GitHub), is open
/// again, in its row and the selection.
#[gpui::test]
fn a_direct_reread_reopens_a_closed_one(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    // #8 closed, as last read at T0.
    let mut opened = opened_before();
    opened[1].updated_at = "2026-11-30T09:00:00Z".into();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened);
    let row = visual.debug_bounds("queue-pull-request-8").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();

    // GitHub answers the issue read asked for #8: open again, since T1.
    let mut reopened = pull_request("gizmos", 8, "Closed gadget", "feature-e");
    reopened.updated_at = "2026-12-02T08:00:00Z".into();
    queue.update(&mut visual, |queue, cx| {
        queue.opened_read.awaited = Some(8);
        queue.apply_refetched_opened(Ok(reopened), cx);
    });
    let states = queue.read_with(&visual, |queue, _| {
        (
            queue.lists().find_opened(8).map(|opened| opened.state),
            queue.selected_pull_request().map(|selected| selected.state),
        )
    });
    assert_eq!(
        states,
        (Some(PullRequestState::Open), Some(PullRequestState::Open))
    );
}

/// A refresh's results, as its two stages hand them to the queue (own
/// lists, then others'), keep the Opened group in memory and in the cache.
#[gpui::test]
fn a_refresh_keeps_the_opened_group(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened_before());

    // The own lists, as `fetch_own_lists` returns them.
    queue.update(&mut visual, |queue, cx| {
        queue.show_own_lists(
            OwnLists {
                authored: vec![pull_request("widgets", 1, "Gadget cache", "feature-a")],
                review_requested: Vec::new(),
                reviewed: Vec::new(),
                details: DetailsByNumber::default(),
                details_error: None,
            },
            cx,
        );
    });
    visual.run_until_parked();
    assert_eq!(opened_ids(&queue, &mut visual), [7, 8]);

    // Then others', as `fetch_and_cache_others` returns them; the refresh ends.
    queue.update(&mut visual, |queue, cx| {
        queue.show_others(
            FetchedOthers {
                pull_requests: Vec::new(),
                synced_until: HashMap::new(),
                error: None,
                throttle: RefreshThrottle::NotThrottled,
            },
            cx,
        );
    });
    visual.run_until_parked();
    assert_eq!(opened_ids(&queue, &mut visual), [7, 8]);
    assert_eq!(cached_opened(&cache), [7, 8]);
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 8, 1]);
}

/// A pull request closed here right after a comment (which a lagging list
/// copy shows as newer than what was known) stays closed across the
/// refresh: the close is stamped with its finish time. A copy newer than
/// that (a real reopen) opens it again. Selection, Opened copy and cached
/// row alike.
#[gpui::test]
fn a_close_here_survives_a_lagging_copy_with_a_newer_comment(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    // gizmos#9, open, last listed at T0.
    let mut opened = opened_before();
    let mut gadget = pull_request("gizmos", 9, "Third gadget", "feature-f");
    gadget.updated_at = "2026-12-01T09:00:00Z".into();
    opened.push(gadget.clone());
    let (queue, cache, mut visual) = queue_window(cx, directory.path(), &opened);
    let row = visual.debug_bounds("queue-pull-request-9").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();

    // A comment at T1, then the close here, finished at T2.
    queue.update(&mut visual, |queue, cx| {
        queue.on_pull_request_finished(9, PullRequestState::Closed, "2026-12-01T10:00:00Z", cx);
    });
    visual.run_until_parked();

    // A refresh whose lists still hold #9 open at T1 (reviewed: no row), cached so too.
    let listed_at = |updated_at: &str| {
        let mut listed = gadget.clone();
        updated_at.clone_into(&mut listed.updated_at);
        listed
    };
    let refresh_with = |listed: PullRequest, visual: &mut VisualTestContext| {
        queue.update(visual, |queue, cx| {
            let mut fetched = queue.take_fetched();
            fetched.reviewed = vec![listed.clone()];
            queue.replace_lists(fetched, cx);
        });
        cache
            .lock()
            .replace_list(PullRequestListKey::REVIEWED, &[listed])
            .unwrap();
        visual.run_until_parked();
    };
    let states = |visual: &mut VisualTestContext| {
        let (selected, opened) = queue.read_with(visual, |queue, _| {
            (
                queue.selected_pull_request().map(|selected| selected.state),
                queue.lists().find_opened(9).map(|opened| opened.state),
            )
        });
        let cached = cache
            .lock()
            .pull_request(9)
            .unwrap()
            .map(|cached| cached.state);
        (selected, opened, cached)
    };
    refresh_with(listed_at("2026-12-01T09:30:00Z"), &mut visual);
    let closed = Some(PullRequestState::Closed);
    assert_eq!(states(&mut visual), (closed, closed, closed));
    assert_eq!(selection(&queue, &mut visual).1, SelectionOrigin::Opened);

    // A copy newer than the close: reopened.
    refresh_with(listed_at("2026-12-01T11:00:00Z"), &mut visual);
    let open = Some(PullRequestState::Open);
    assert_eq!(states(&mut visual), (open, open, open));
}

/// A repository group folded before the search opens for it: `#2` shows
/// widgets#2 and Return selects it; clearing the query folds it again,
/// the saved fold untouched.
#[gpui::test]
fn a_search_opens_a_folded_repository(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    let widgets = RepoRef {
        owner: "octo".into(),
        name: "widgets".into(),
    };
    queue.update(&mut visual, |queue, cx| {
        queue.toggle_repository_group(&widgets, cx);
    });
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 8]);

    // Searching shows the match inside the folded group; Return selects it.
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("#2");
    visual.run_until_parked();
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    assert_eq!(
        selection(&queue, &mut visual),
        (Some(2), SelectionOrigin::Listed)
    );

    // Clearing the query brings the saved fold back.
    visual.simulate_keystrokes("cmd-k escape");
    visual.run_until_parked();
    assert_eq!(field_text(&queue, &mut visual), "");
    assert_eq!(shown_numbers(&queue, &mut visual), [7, 8]);
    let is_folded = queue.read_with(&visual, |queue, _| queue.is_repository_collapsed(&widgets));
    assert!(is_folded);
}

/// A folded stack opens for a search matching one of its layers, and folds
/// again once the query is cleared.
#[gpui::test]
fn a_search_opens_a_folded_stack(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    // widgets#2 builds on widgets#1's branch: one stack.
    let authored = [pull_request("widgets", 1, "Gadget cache", "feature-a"), {
        let mut on_top = pull_request("widgets", 2, "Sprocket polish", "feature-b");
        on_top.branches.as_mut().unwrap().base_ref = "feature-a".into();
        on_top
    }];
    let (queue, _, mut visual) = queue_window_with(cx, directory.path(), &authored, &[]);
    queue.update(&mut visual, |queue, cx| {
        let key = queue.trees.key(&authored[0].repo, 1).unwrap().clone();
        queue.toggle_stack_group(&key, cx);
    });
    let is_stack_folded = |visual: &mut VisualTestContext| {
        queue.read_with(visual, |queue, _| {
            queue
                .rows()
                .iter()
                .any(|row| matches!(row, QueueRow::StackHeader(group) if group.is_collapsed))
        })
    };
    assert!(is_stack_folded(&mut visual));
    assert_eq!(shown_numbers(&queue, &mut visual), Vec::<u64>::new());

    // The layer matching `#2` shows (its neighbour dimmed), and Return selects it.
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("#2");
    visual.run_until_parked();
    assert!(!is_stack_folded(&mut visual));
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    assert_eq!(selection(&queue, &mut visual).0, Some(2));

    // Cleared: folded again.
    visual.simulate_keystrokes("cmd-k escape");
    visual.run_until_parked();
    assert!(is_stack_folded(&mut visual));
}
