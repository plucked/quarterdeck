use std::collections::HashMap;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use qd_cache::{BranchSide, HiddenBranchRule, PullRequestListKey, QueueTab};
use qd_github::{PullRequest, PullRequestBranches, PullRequestState, RepoRef, User};

use crate::app_commands::install_app_commands;
use crate::app_services::AppServices;
use crate::app_settings::AppSettings;
use crate::app_update::AppUpdater;
use crate::avatar_images::AvatarImages;
use crate::review_queue::ReviewQueue;
use crate::review_queue::fetch_queue_lists::{DetailsByNumber, FetchedOthers, OwnLists};
use crate::review_queue::queue_row::QueueRow;
use crate::review_queue::refresh_throttle::RefreshThrottle;
use crate::review_queue::refreshed_version::RefreshedVersion;
use crate::review_queue::restore_phase::RestorePhase;
use crate::review_queue::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;
use crate::ui_state::UiStateRecorder;

/// Pull request `number` of `octo/{name}` titled `title`, from `head` into `main`.
fn pull_request(name: &str, number: u64, title: &str, head: &str) -> PullRequest {
    PullRequest {
        id: number,
        number,
        repo: RepoRef {
            owner: "octo".into(),
            name: name.into(),
        },
        title: title.into(),
        body: None,
        author: User {
            login: "ana".into(),
            avatar_url: String::new(),
        },
        html_url: String::new(),
        draft: false,
        state: PullRequestState::Open,
        created_at: "start".into(),
        updated_at: "version".into(),
        labels: Vec::new(),
        stack: None,
        branches: Some(PullRequestBranches {
            head_ref: head.into(),
            base_ref: "main".into(),
            head_repository: Some(format!("octo/{name}")),
            default_branch: Some("main".into()),
            revision: None,
        }),
        viewer_review: None,
    }
}

/// Gizmos#7 "Old gadget", merged, and gizmos#8 "Closed gadget", closed:
/// the pull requests opened before the launch in most scenarios.
fn opened_before() -> Vec<PullRequest> {
    let mut merged = pull_request("gizmos", 7, "Old gadget", "feature-d");
    merged.state = PullRequestState::Merged;
    let mut closed = pull_request("gizmos", 8, "Closed gadget", "feature-e");
    closed.state = PullRequestState::Closed;
    vec![merged, closed]
}

/// Mine as most scenarios have it: widgets#1 "Gadget cache" and widgets#2
/// "Sprocket polish", both into `main`.
fn mine() -> Vec<PullRequest> {
    vec![
        pull_request("widgets", 1, "Gadget cache", "feature-a"),
        pull_request("widgets", 2, "Sprocket polish", "feature-b"),
    ]
}

/// An offline queue over a cache holding Mine ([`mine`]), To review
/// (gears#3 "Gadget tray") and the Opened group (`opened`). Launch selects
/// Mine's first.
fn queue_window(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    opened: &[PullRequest],
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    queue_window_with(cx, directory, &mine(), opened)
}

/// [`queue_window`] with Mine holding `authored` instead.
fn queue_window_with(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    authored: &[PullRequest],
    opened: &[PullRequest],
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    // An isolated cache and UI state, without a GitHub client.
    let database = directory.join("cache");
    let recorder = UiStateRecorder::open(&database).unwrap();
    let cache = SharedCache::new(qd_cache::GitHubCache::open(&database).unwrap());
    {
        let mut cache = cache.lock();
        cache
            .replace_list(PullRequestListKey::AUTHORED, authored)
            .unwrap();
        cache
            .replace_list(
                PullRequestListKey::REVIEW_REQUESTED,
                &[pull_request("gears", 3, "Gadget tray", "feature-c")],
            )
            .unwrap();
        cache
            .replace_list(PullRequestListKey::OPENED, opened)
            .unwrap();
    }
    let services = AppServices {
        github: Err("offline".into()),
        token_source: None,
        cache: cache.clone(),
        database,
    };
    cx.update(|app| {
        app.set_global(AppSettings::load(&recorder));
        app.set_global(recorder);
        AvatarImages::install(app);
        install_app_commands(app);
        AppUpdater::start(app);
    });

    // The queue in a window, settled.
    let window = cx.add_window(|window, cx| ReviewQueue::new(services, window, cx));
    cx.run_until_parked();
    let queue = window.root(cx).unwrap();
    (
        queue,
        cache,
        VisualTestContext::from_window(window.into(), cx),
    )
}

/// The ids of the cached Opened list.
fn cached_opened(cache: &SharedCache) -> Vec<u64> {
    cache
        .lock()
        .list(PullRequestListKey::OPENED)
        .unwrap()
        .iter()
        .map(|opened| opened.id)
        .collect()
}

/// The ids of the Opened list in memory.
fn opened_ids(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> Vec<u64> {
    queue.read_with(visual, |queue, _| {
        queue
            .lists()
            .opened
            .iter()
            .map(|opened| opened.id)
            .collect()
    })
}

/// The selected pull request's number and where it came from.
fn selection(
    queue: &Entity<ReviewQueue>,
    visual: &mut VisualTestContext,
) -> (Option<u64>, SelectionOrigin) {
    queue.read_with(visual, |queue, _| {
        (
            queue
                .selected_pull_request()
                .map(|selected| selected.number),
            queue.selection_origin,
        )
    })
}

/// The search field's text.
fn field_text(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> String {
    queue.read_with(visual, |queue, cx| {
        queue.search_input().read(cx).text().to_owned()
    })
}

/// The counts the three tabs show.
fn tab_counts(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> [usize; 3] {
    queue.read_with(visual, |queue, _| {
        [
            queue.tab_count(QueueTab::Authored),
            queue.tab_count(QueueTab::ReviewRequested),
            queue.tab_count(QueueTab::Others),
        ]
    })
}

/// The numbers of the pull requests the rows show, top to bottom (opened ones too).
fn shown_numbers(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> Vec<u64> {
    queue.read_with(visual, |queue, _| {
        queue
            .rows()
            .iter()
            .filter_map(|row| match row {
                QueueRow::Opened(index) => queue.lists().opened.get(*index),
                row => row
                    .pull_request_index()
                    .and_then(|index| queue.shown_list().get(index)),
            })
            .map(|pull_request| pull_request.number)
            .collect()
    })
}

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
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0]);

    // Typing goes nowhere until cmd-k focuses the field.
    visual.simulate_input("sprocket");
    assert_eq!(field_text(&queue, &mut visual), "");
    visual.simulate_keystrokes("cmd-k");
    visual.simulate_input("sprocket");
    visual.run_until_parked();

    // Only the match shows; the counts say which tab has it; the selection stays.
    assert_eq!(shown_numbers(&queue, &mut visual), [2]);
    assert_eq!(tab_counts(&queue, &mut visual), [1, 0, 0]);
    assert_eq!(selection(&queue, &mut visual).0, Some(1));
    assert!(visual.debug_bounds("pull-request-title-1-line").is_some());

    // A word of other tabs moves the counts there; the opened one matches too.
    visual.simulate_keystrokes("cmd-a backspace");
    visual.simulate_input("gadget");
    visual.run_until_parked();
    assert_eq!(tab_counts(&queue, &mut visual), [1, 1, 0]);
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
    assert_eq!(tab_counts(&queue, &mut visual), [2, 1, 0]);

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
/// read back open is open again, in its row and the selection.
#[gpui::test]
fn a_direct_reread_reopens_a_closed_one(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (queue, _, mut visual) = queue_window(cx, directory.path(), &opened_before());
    let row = visual.debug_bounds("queue-pull-request-8").unwrap();
    visual.simulate_click(row.center(), Modifiers::none());
    visual.run_until_parked();

    // GitHub answers the issue read: #8 is open again.
    let reopened = pull_request("gizmos", 8, "Closed gadget", "feature-e");
    queue.update(&mut visual, |queue, cx| {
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
