//! The queue in a test window, offline, over an isolated cache, and what
//! the scenarios read back from it.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use qd_cache::{PinnedPullRequest, PullRequestListKey, QueueTab, ReviewQueueViewState};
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
use crate::review_queue::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;
use crate::ui_state::UiStateRecorder;

/// Pull request `number` of `octo/{name}` titled `title`, from `head` into `main`.
pub(super) fn pull_request(name: &str, number: u64, title: &str, head: &str) -> PullRequest {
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
        diff_stats: None,
    }
}

/// Gizmos#7 "Old gadget", merged, and gizmos#8 "Closed gadget", closed:
/// the pull requests opened before the launch in most scenarios.
pub(super) fn opened_before() -> Vec<PullRequest> {
    let mut merged = pull_request("gizmos", 7, "Old gadget", "feature-d");
    merged.state = PullRequestState::Merged;
    let mut closed = pull_request("gizmos", 8, "Closed gadget", "feature-e");
    closed.state = PullRequestState::Closed;
    vec![merged, closed]
}

/// Mine as most scenarios have it: widgets#1 "Gadget cache" and widgets#2
/// "Sprocket polish", both into `main`.
pub(super) fn mine() -> Vec<PullRequest> {
    vec![
        pull_request("widgets", 1, "Gadget cache", "feature-a"),
        pull_request("widgets", 2, "Sprocket polish", "feature-b"),
    ]
}

/// An offline queue over a cache holding Mine ([`mine`]), To review
/// (gears#3 "Gadget tray") and the Opened group (`opened`). Launch selects
/// Mine's first.
pub(super) fn queue_window(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    opened: &[PullRequest],
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    queue_window_with(cx, directory, &mine(), opened)
}

/// [`queue_window`] with Mine holding `authored` instead.
pub(super) fn queue_window_with(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    authored: &[PullRequest],
    opened: &[PullRequest],
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    queue_window_from(
        cx,
        directory,
        &QueueSetup {
            authored,
            opened,
            ..QueueSetup::default()
        },
    )
}

/// What the cache and the saved UI state hold before a launch.
#[derive(Default)]
pub(super) struct QueueSetup<'setup> {
    /// Mine.
    pub authored: &'setup [PullRequest],
    /// The Opened group.
    pub opened: &'setup [PullRequest],
    /// Pinned in this order, each with its cached row.
    pub pinned: &'setup [PullRequest],
    /// Pinned after those, without a cached row (as after Clear cache).
    pub pins_without_rows: &'setup [PinnedPullRequest],
    /// The saved pins hold a row that no longer reads (a negative id), so
    /// reading them at launch fails.
    pub has_damaged_pin: bool,
    /// The queue's view state saved before the launch.
    pub view: Option<ReviewQueueViewState>,
}

/// An offline queue over a cache holding `setup` and To review (gears#3
/// "Gadget tray").
pub(super) fn queue_window_from(
    cx: &mut TestAppContext,
    directory: &std::path::Path,
    setup: &QueueSetup<'_>,
) -> (Entity<ReviewQueue>, SharedCache, VisualTestContext) {
    // An isolated cache and UI state, without a GitHub client.
    let database = directory.join("cache");
    let recorder = UiStateRecorder::open(&database).unwrap();
    let cache = SharedCache::new(qd_cache::GitHubCache::open(&database).unwrap());

    // The saved pins and view, as a previous session left them.
    {
        let store = recorder.shared_store();
        let store = store.lock();
        let pins: Vec<PinnedPullRequest> = setup
            .pinned
            .iter()
            .map(|pinned| PinnedPullRequest {
                id: pinned.id,
                repo: pinned.repo.clone(),
                number: pinned.number,
            })
            .chain(setup.pins_without_rows.iter().cloned())
            .collect();
        store.put_pinned_pull_requests(&pins).unwrap();
        if let Some(view) = &setup.view {
            store.put_review_queue_view_state(view).unwrap();
        }
    }
    if setup.has_damaged_pin {
        damage_saved_pins(&database);
    }
    {
        let mut cache = cache.lock();
        cache
            .replace_list(PullRequestListKey::PINNED, setup.pinned)
            .unwrap();
        cache
            .replace_list(PullRequestListKey::AUTHORED, setup.authored)
            .unwrap();
        cache
            .replace_list(
                PullRequestListKey::REVIEW_REQUESTED,
                &[pull_request("gears", 3, "Gadget tray", "feature-c")],
            )
            .unwrap();
        cache
            .replace_list(PullRequestListKey::OPENED, setup.opened)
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
pub(super) fn cached_opened(cache: &SharedCache) -> Vec<u64> {
    cache
        .lock()
        .list(PullRequestListKey::OPENED)
        .unwrap()
        .iter()
        .map(|opened| opened.id)
        .collect()
}

/// The ids of the Opened list in memory.
pub(super) fn opened_ids(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> Vec<u64> {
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
pub(super) fn selection(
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
pub(super) fn field_text(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> String {
    queue.read_with(visual, |queue, cx| {
        queue.search_input().read(cx).text().to_owned()
    })
}

/// The counts the four tabs show.
pub(super) fn tab_counts(
    queue: &Entity<ReviewQueue>,
    visual: &mut VisualTestContext,
) -> [usize; 4] {
    queue.read_with(visual, |queue, _| {
        QueueTab::ALL.map(|tab| queue.tab_count(tab))
    })
}

/// The numbers of the pull requests the rows show, top to bottom (opened ones too).
pub(super) fn shown_numbers(
    queue: &Entity<ReviewQueue>,
    visual: &mut VisualTestContext,
) -> Vec<u64> {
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

/// Gizmos#9 "Third gadget": in no list, pinned in most scenarios.
pub(super) fn third_gadget() -> PullRequest {
    pull_request("gizmos", 9, "Third gadget", "feature-f")
}

/// The ids of the pinned pull requests in memory, in pin order.
pub(super) fn pinned_ids(queue: &Entity<ReviewQueue>, visual: &mut VisualTestContext) -> Vec<u64> {
    queue.read_with(visual, |queue, _| {
        queue
            .lists()
            .pinned
            .iter()
            .map(|pinned| pinned.id)
            .collect()
    })
}

/// The ids of the cached pinned list (the rows kept from expiring).
pub(super) fn cached_pinned(cache: &SharedCache) -> Vec<u64> {
    cache
        .lock()
        .list(PullRequestListKey::PINNED)
        .unwrap()
        .iter()
        .map(|pinned| pinned.id)
        .collect()
}

/// The pins as saved in the UI state, once the batched write ran.
pub(super) fn saved_pins(visual: &mut VisualTestContext) -> Vec<u64> {
    visual.executor().advance_clock(Duration::from_secs(1));
    visual.run_until_parked();
    visual.update(|_, app| {
        app.global::<UiStateRecorder>()
            .saved_pinned_pull_requests()
            .unwrap()
            .iter()
            .map(|pin| pin.id)
            .collect()
    })
}

/// Clicks the element with debug selector `selector`.
pub(super) fn click(visual: &mut VisualTestContext, selector: &'static str) {
    let bounds = visual.debug_bounds(selector).unwrap();
    visual.simulate_click(bounds.center(), Modifiers::none());
    visual.run_until_parked();
}

/// A refresh as its two stages hand the queue their results: Mine as
/// `authored`, To review empty, no others.
pub(super) fn refresh_with(
    queue: &Entity<ReviewQueue>,
    authored: Vec<PullRequest>,
    visual: &mut VisualTestContext,
) {
    queue.update(visual, |queue, cx| {
        queue.show_own_lists(
            OwnLists {
                authored,
                review_requested: Vec::new(),
                reviewed: Vec::new(),
                details: DetailsByNumber::default(),
                details_error: None,
            },
            cx,
        );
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
}

/// Adds a saved pin that no longer reads (a negative id) to the database
/// at `database`.
fn damage_saved_pins(database: &std::path::Path) {
    rusqlite::Connection::open(database)
        .unwrap()
        .execute(
            "INSERT INTO pinned_pull_requests (pr_id, repo_owner, repo_name, number, position)
             VALUES (-5, 'octo', 'gizmos', 5, 99)",
            [],
        )
        .unwrap();
}

/// How many saved pins the database at `database` holds, readable or not.
pub(super) fn saved_pin_rows(database: &std::path::Path) -> i64 {
    rusqlite::Connection::open(database)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM pinned_pull_requests", [], |row| {
            row.get(0)
        })
        .unwrap()
}
