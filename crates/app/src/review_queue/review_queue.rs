use std::collections::HashMap;

use gpui::{
    App, Context, Entity, FocusHandle, ListAlignment, ListOffset, ListState, SharedString,
    Subscription, Task, Window, div, prelude::*, px,
};
use qd_cache::{
    BriefIndex, FoldedGroups, HiddenBranchRule, PanelVisibility, PinnedPullRequest, QueueTab,
    RepositoryOthersFilter, ReviewQueueViewState,
};
use qd_github::{PullRequest, PullRequestStack, RepoRef};

use super::collapsed_groups::CollapsedGroups;
use super::fetch_queue_lists::read_cached_lists;
use super::flat_repository_names::FlatRepositoryNames;
use super::hidden_branches::without_hidden_branches;
use super::open_target::OpenTarget;
use super::opened_read_state::OpenedReadState;
use super::opening_layer::OpeningLayer;
use super::others_tab::OthersTab;
use super::pin_storage::PinStorage;
use super::pinned_read_state::PinnedReadState;
use super::pull_request_opening::OpeningPullRequest;
use super::queue_lists::QueueLists;
use super::queue_row::QueueRow;
use super::queue_search::{QueueSearch, SearchedLists};
use super::queue_selection::PendingRestore;
use super::queue_stacks::read_cached_stacks;
use super::queue_trees::QueueTrees;
use super::refresh_progress::RefreshProgress;
use super::refresh_schedule::RefreshSchedule;
use super::refresh_status::RefreshStatus;
use super::refreshed_version::RefreshedVersion;
use super::resolved_target::ResolvedTarget;
use super::restore_phase::RestorePhase;
use super::row_placement::RowPlacement;
use super::row_progress_rendering::RowProgress;
use super::row_repository_label::RowRepositoryLabel;
use super::selection_origin::SelectionOrigin;
use super::shown_pull_requests::ShownPullRequests;
use super::stack_key::StackKey;
use super::tab_target::TabTarget;
use crate::app_commands::{REVIEW_QUEUE_CONTEXT, ToggleFocusMode};
use crate::app_services::AppServices;
use crate::app_settings::AppSettings;
use crate::app_update::AppUpdater;
use crate::avatar_images::AvatarImages;
use crate::display_text::unix_now;
use crate::pull_request_detail::{DetailEvent, PullRequestDetail};
use crate::text_area::{TextArea, TextAreaEvent};
use crate::theme;
use crate::ui_state::{UiStateRecorder, read_brief_index};

/// How far past the sidebar's edges rows are laid out, so scrolling shows no gaps.
const QUEUE_LIST_OVERDRAW: f32 = 300.;
/// Clears the native window buttons when the app toolbar is hidden.
const FOCUS_WINDOW_INSET: f32 = 32.;
/// What the empty search field says.
const SEARCH_PLACEHOLDER: &str = "Filter queue… (⌘K)";

/// Which folds the sidebar's rows follow.
#[derive(Clone, Copy)]
enum FoldSet {
    /// No query: the folds the user made, saved across launches.
    Saved,
    /// While a query is typed: its own folds, all open at the start (every
    /// group shown holds a match, so nothing the search finds is folded
    /// away); folded here only for this search, never saved.
    Search,
}

/// What the queue restores from the UI state saved before the relaunch.
/// Nothing saved, or a row that no longer reads, restores nothing (the
/// defaults).
struct SavedQueueState {
    sidebar_width: f32,
    view_state: ReviewQueueViewState,
    folded_groups: FoldedGroups,
    others_filters: Vec<RepositoryOthersFilter>,
    pins: Vec<PinnedPullRequest>,
    /// Whether the pins read, so they may be written this session.
    pin_storage: PinStorage,
    /// Stored viewed file counts per pull request id.
    viewed_counts: HashMap<u64, usize>,
}

impl SavedQueueState {
    /// Reads it on the main thread: a few small local rows, read at startup only.
    fn read(cx: &App) -> Self {
        let recorder = cx.global::<UiStateRecorder>();
        // Pins that do not read leave pinning off rather than be overwritten by the next pin.
        let (pins, pin_storage) = match recorder.saved_pinned_pull_requests() {
            Ok(pins) => (pins, PinStorage::Writable),
            Err(_) => (Vec::new(), PinStorage::SavedPinsUnreadable),
        };
        Self {
            sidebar_width: recorder.saved_panel_widths().unwrap_or_default().sidebar,
            view_state: recorder.saved_review_queue_view_state().unwrap_or_default(),
            folded_groups: recorder.saved_folded_groups(),
            others_filters: recorder.saved_others_filters(),
            pins,
            pin_storage,
            viewed_counts: recorder.saved_viewed_counts(),
        }
    }
}

/// The main view: the viewer's own pull requests, those that request their
/// review, others' in the watched repositories and the pinned ones on the
/// left (the Mine, To review, Others and Pinned tabs, the first three
/// grouped by repository and stack), and the selected one in a
/// [`PullRequestDetail`] on the right.
///
/// The lists are shown from the cache at once and refreshed from GitHub in
/// the background: at launch, on cmd-r, on a timer after each refresh and
/// when the window becomes active with a stale queue.
///
/// The tab, selection and detail scroll are recorded as UI state on every
/// change and restored after a relaunch; a selected pull request that left
/// the lists falls back to no selection after startup, unless it was opened from a stack.
/// Launch without a restorable selection opens the first Mine stack, else its first PR.
///
/// Its impl is split by topic over this module's files (refresh, selection,
/// stacks, layer opening, actions, rendering); the fields those files change
/// are `pub(super)`, the rest stay private behind accessors.
pub struct ReviewQueue {
    pub(super) services: AppServices,
    focus: FocusHandle,
    /// Every pull request the last refresh (or the cache) found; the
    /// refresh brings these up to date.
    pub(super) fetched: QueueLists,
    /// The lists the tabs show: `fetched` without what the hidden branch
    /// rules hide.
    pub(super) lists: QueueLists,
    /// The hidden branch rules `lists` were made with.
    pub(super) hidden_branch_rules: Vec<HiddenBranchRule>,
    tab: QueueTab,
    /// Whether the sidebar (the lists) shows.
    sidebar_visibility: PanelVisibility,
    /// The sidebar rows of the shown tab.
    rows: Vec<QueueRow>,
    /// The repository names the flat rows among `rows` hold under more
    /// than one owner, worked out with them.
    flat_repository_names: FlatRepositoryNames,
    /// The search field above the rows.
    search_input: Entity<TextArea>,
    /// What the field asks for, and what it finds: the tabs show only that.
    pub(super) search: QueueSearch,
    /// A pull request being fetched to be opened (an "Open …" row).
    pub(super) opening: Option<OpeningPullRequest>,
    /// Why the last pull request could not be opened.
    pub(super) open_error: Option<SharedString>,
    /// The re-reads of opened pull requests: the one in flight, the pull
    /// request it awaits, when each was last read.
    pub(super) opened_read: OpenedReadState,
    /// The "Open …" targets opened this session and the pull request each
    /// turned out to be (a renamed repository answers under its new name).
    pub(super) resolved: Vec<ResolvedTarget>,
    /// The cache write of a pull request merged or closed here.
    pub(super) finished_write_task: Option<Task<()>>,
    /// How often an Opened row's own click handler ran: a click on its ×
    /// must not reach it (checked by the tests).
    #[cfg(test)]
    pub(super) opened_row_clicks: usize,
    /// The last write of the opened list to the cache (each waits for the one before).
    pub(super) opened_write_task: Option<Task<()>>,
    /// The last write of the pinned rows to the cache (each waits for the one before).
    pub(super) pinned_write_task: Option<Task<()>>,
    /// Whether the saved pins read at launch, so pins may change and be saved.
    pub(super) pin_storage: PinStorage,
    /// The read of the pins no list holds, after a refresh: its task, the
    /// pins it awaits, the pins GitHub did not find.
    pub(super) pinned_read: PinnedReadState,
    /// Why the last pin was refused (the cap), until the pins change or
    /// another pull request is selected.
    pub(super) pin_notice: Option<SharedString>,
    pub(super) trees: QueueTrees,
    /// The repositories and stacks folded in the sidebar.
    collapsed: CollapsedGroups,
    /// The groups folded during the current search (none when it starts),
    /// which the rows follow instead while a query is typed.
    search_collapsed: CollapsedGroups,
    pub(super) selected: Option<PullRequest>,
    pub(super) selection_origin: SelectionOrigin,
    /// What the running refresh did to the selection's version, so it
    /// re-checks the shown commits only when nothing asked for them yet.
    pub(super) refreshed_version: RefreshedVersion,
    pub(super) refresh_status: RefreshStatus,
    /// Step progress of the refresh currently in flight, when refreshing.
    pub(super) refresh_progress: Option<RefreshProgress>,
    pub(super) refresh_schedule: RefreshSchedule,
    /// The sidebar list: rows differ in height (a stack layer is one line).
    queue_list: ListState,
    /// The right pane; it re-renders on its own when it scrolls.
    detail: Entity<PullRequestDetail>,
    /// Which pull requests have a stored brief, marked in the sidebar.
    brief_index: BriefIndex,
    /// Viewed file counts per pull request id (seeded from UI state, updated live).
    pub(super) viewed_counts: HashMap<u64, usize>,
    /// Diff stats derived from loaded files for pull requests opened this session.
    pub(super) loaded_diff_stats: HashMap<u64, qd_github::PullRequestDiffStats>,
    /// Background backfill of missing PR diff stats in small GraphQL batches.
    pub(super) diff_stats_task: Option<Task<()>>,
    /// The read of `brief_index` in flight.
    brief_index_task: Option<Task<()>>,
    /// The saved selection, until the lists it is in have loaded.
    pub(super) pending_restore: Option<PendingRestore>,
    /// Launch may choose Mine until a user choice or the first refreshed queue settles it.
    pub(super) startup_selection_pending: bool,
    /// The in-flight refresh; a new one starts only after it finished.
    pub(super) refresh_task: Option<Task<()>>,
    /// A refresh was asked for while one ran; it runs once that one finishes.
    pub(super) is_refresh_requested: bool,
    /// The timer waiting for the next timed refresh; any refresh replaces it.
    pub(super) auto_refresh_task: Option<Task<()>>,
    /// 1-second UI tick while refreshing so rate-limit counts and reset countdowns update live.
    pub(super) refresh_tick_task: Option<Task<()>>,
    /// A stack layer in no list, being fetched to be shown.
    pub(super) opening_layer: Option<OpeningLayer>,
    /// Why the last stack layer could not be opened.
    pub(super) layer_error: Option<SharedString>,
    /// The sidebar's width, as dragged (and saved).
    sidebar_width: f32,
    /// The layers of the listed pull requests' stacks, so the sidebar shows
    /// whole stacks; from the cache at launch, checked after each refresh.
    pub(super) stacks: HashMap<StackKey, PullRequestStack>,
    /// The check of those stacks with GitHub; replacing it cancels the previous one.
    pub(super) stacks_task: Option<Task<()>>,
    /// The Others tab: watched repositories, their filters, what passes.
    others_tab: OthersTab,
    /// Keep the window activation, detail, updater, settings, avatar and
    /// search field observers registered.
    _subscriptions: [Subscription; 6],
}

impl ReviewQueue {
    /// Shows the cached lists and starts a refresh from GitHub.
    pub fn new(services: AppServices, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Focus the view so its key bindings (cmd-r) reach it.
        let focus = cx.focus_handle();
        window.focus(&focus);

        // Refresh a stale queue when the user comes back to the window.
        let activation_subscription =
            cx.observe_window_activation(window, Self::on_window_activation_changed);

        // What was saved before the relaunch: the tab, selection, folds, widths, filters, pins.
        let saved = SavedQueueState::read(cx);

        // The cache is local and small, so it is read synchronously at
        // startup; the pins are kept even when it cannot be read (as placeholders).
        let (lists, refresh_status) = match read_cached_lists(&services.cache, &saved.pins) {
            Ok(lists) => (lists, RefreshStatus::Idle),
            Err(error) => {
                let mut lists = QueueLists::default();
                lists.restore_pinned(&saved.pins, |_| None);
                (
                    lists,
                    RefreshStatus::Failed(format!("cache: {error:#}").into()),
                )
            }
        };

        // The cached layers of the listed stacks; local and small, read at startup.
        let stacks = read_cached_stacks(&services.cache, &lists);

        // The detail pane reports its scrolling (to save it) and the layers it opens.
        let detail = cx.new(|cx| PullRequestDetail::new(services.clone(), cx));
        let detail_subscription = cx.subscribe(&detail, |queue, _, event: &DetailEvent, cx| {
            queue.on_detail_event(event, cx);
        });

        // The search field above the rows narrows every tab as it is typed in.
        let search_input = cx.new(|cx| TextArea::single_line_frameless(SEARCH_PLACEHOLDER, cx));
        let search_subscription = cx.subscribe_in(
            &search_input,
            window,
            |queue, _, event: &TextAreaEvent, window, cx| {
                queue.on_search_field_event(*event, window, cx);
            },
        );

        let hidden_branch_rules = AppSettings::hidden_branch_rules(cx).to_vec();
        let shown_lists = without_hidden_branches(&lists, &hidden_branch_rules);
        let trees = QueueTrees::build(shown_lists.iter(), &stacks);
        let mut queue = Self {
            trees,
            services,
            focus,
            lists: shown_lists,
            fetched: lists,
            hidden_branch_rules,
            tab: saved.view_state.tab,
            sidebar_visibility: saved.view_state.sidebar,
            rows: Vec::new(),
            flat_repository_names: FlatRepositoryNames::default(),
            search_input,
            search: QueueSearch::default(),
            opening: None,
            open_error: None,
            opened_read: OpenedReadState::default(),
            resolved: Vec::new(),
            finished_write_task: None,
            #[cfg(test)]
            opened_row_clicks: 0,
            opened_write_task: None,
            pinned_write_task: None,
            pin_storage: saved.pin_storage,
            pinned_read: PinnedReadState::default(),
            pin_notice: None,
            collapsed: CollapsedGroups::from_saved(saved.folded_groups),
            search_collapsed: CollapsedGroups::default(),
            selected: None,
            selection_origin: SelectionOrigin::Listed,
            refreshed_version: RefreshedVersion::Unchanged,
            refresh_status,
            refresh_progress: None,
            refresh_schedule: RefreshSchedule::default(),
            queue_list: ListState::new(0, ListAlignment::Top, px(QUEUE_LIST_OVERDRAW)),
            detail,
            pending_restore: PendingRestore::from_saved(&saved.view_state),
            startup_selection_pending: true,
            refresh_task: None,
            is_refresh_requested: false,
            auto_refresh_task: None,
            refresh_tick_task: None,
            opening_layer: None,
            layer_error: None,
            sidebar_width: saved.sidebar_width,
            stacks,
            stacks_task: None,
            brief_index: BriefIndex::default(),
            viewed_counts: saved.viewed_counts,
            loaded_diff_stats: HashMap::new(),
            diff_stats_task: None,
            brief_index_task: None,
            others_tab: OthersTab::new(
                AppSettings::watched_repositories(cx).to_vec(),
                saved.others_filters,
            ),
            _subscriptions: [
                activation_subscription,
                detail_subscription,
                // The top bar offers the restart once an update is ready.
                cx.observe(&AppUpdater::global(cx), |_, _, cx| cx.notify()),
                // A change of the watched repositories refetches the Others tab.
                cx.observe_global::<AppSettings>(Self::on_settings_changed),
                // Author chips show avatars as they arrive.
                cx.observe(&AvatarImages::global(cx), |_, _, cx| cx.notify()),
                search_subscription,
            ],
        };
        queue.initialize_view(cx);
        queue
    }

    /// Populates initial rows, restores saved selection, and kicks off background loads.
    fn initialize_view(&mut self, cx: &mut Context<Self>) {
        self.loaded_diff_stats = self
            .services
            .cache
            .lock()
            .cached_file_diff_stats()
            .unwrap_or_default();
        self.update_shown_lists();
        self.request_author_avatars(cx);
        self.rebuild_rows();
        self.restore_selection(RestorePhase::Cached, cx);
        self.select_startup_default(RestorePhase::Cached, cx);
        self.refresh(cx);
        self.load_brief_index(cx);
    }

    /// Summary diff size and local viewed progress for `pull_request`, when known.
    pub(super) fn row_progress(&self, pull_request: &PullRequest) -> Option<RowProgress> {
        let stats = pull_request
            .diff_stats
            .or_else(|| self.loaded_diff_stats.get(&pull_request.id).copied())?;
        let viewed = self.viewed_counts.get(&pull_request.id).copied().unwrap_or(0);
        Some(RowProgress::new(stats, viewed))
    }

    /// Reads which pull requests have a stored brief, on the background
    /// executor, and redraws the sidebar with their marks.
    pub(super) fn load_brief_index(&mut self, cx: &mut Context<Self>) {
        let store = cx.global::<UiStateRecorder>().shared_store();
        self.brief_index_task = Some(cx.spawn(async move |queue, cx| {
            let index = cx
                .background_executor()
                .spawn(async move { read_brief_index(&store) })
                .await;
            queue
                .update(cx, |queue, cx| {
                    queue.brief_index = index;
                    cx.notify();
                })
                .ok();
        }));
    }

    /// Whether pull request `number` of `repo` has a stored brief.
    pub(super) fn has_brief(&self, repo: &RepoRef, number: u64) -> bool {
        self.brief_index.has_brief(repo, number)
    }

    pub(super) fn queue_list(&self) -> &ListState {
        &self.queue_list
    }

    pub(super) fn tab(&self) -> QueueTab {
        self.tab
    }

    pub(super) fn sidebar_visibility(&self) -> PanelVisibility {
        self.sidebar_visibility
    }

    pub(super) fn detail(&self) -> &Entity<PullRequestDetail> {
        &self.detail
    }

    /// Starts the shown stack's combined review at layer `number` of `repo`
    /// (a shift-click on its row); `false` when another stack is shown.
    pub(super) fn start_combined_at(
        &mut self,
        repo: &RepoRef,
        number: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        self.detail
            .update(cx, |detail, cx| detail.start_combined_at(repo, number, cx))
    }

    /// Shows or hides the sidebar, and saves it.
    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.detail.read(cx).is_focus_mode() {
            return;
        }
        self.sidebar_visibility = self.sidebar_visibility.toggled();
        self.record_view_state(cx);
        cx.notify();
    }

    /// Gives the current review view the window or restores the surrounding chrome.
    pub(super) fn toggle_focus_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.detail.update(cx, PullRequestDetail::toggle_focus_mode) {
            // The keyboard shortcut must still work if focus was in a now-hidden panel.
            self.focus.focus(window);
            cx.notify();
        }
    }

    /// The lists the tabs show (without what the hidden branch rules hide).
    pub(super) fn lists(&self) -> &QueueLists {
        &self.lists
    }

    /// The hidden branch rules the shown lists were made with.
    pub(super) fn hidden_branch_rules(&self) -> &[HiddenBranchRule] {
        &self.hidden_branch_rules
    }

    /// Takes every pull request found, to show them again with
    /// [`Self::replace_lists`].
    pub(super) fn take_fetched(&mut self) -> QueueLists {
        std::mem::take(&mut self.fetched)
    }

    /// The pull requests in the active tab after its filters (before the
    /// search): what the tab's rows index into.
    pub(super) fn shown_list(&self) -> &[PullRequest] {
        self.shown_pull_requests().tab_list(self.tab)
    }

    /// What the tabs show without a search: which pull requests have a row.
    pub(super) fn shown_pull_requests(&self) -> ShownPullRequests<'_> {
        ShownPullRequests {
            lists: &self.lists,
            others_shown: self.others_tab.shown(),
        }
    }

    /// The indexes in [`Self::shown_list`] of the pull requests the tab's
    /// rows show: all of them, or the search's matches while a query is typed.
    fn shown_indexes(&self) -> Vec<usize> {
        match self.search.matches() {
            Some(matches) => matches.of_tab(self.tab).to_vec(),
            None => (0..self.shown_list().len()).collect(),
        }
    }

    /// How many pull requests `tab`'s label counts: its list (Others: what
    /// its filters pass), or its matches while a query is typed.
    pub(super) fn tab_count(&self, tab: QueueTab) -> usize {
        match self.search.matches() {
            Some(matches) => matches.of_tab(tab).len(),
            None => self.shown_pull_requests().tab_list(tab).len(),
        }
    }

    pub(super) fn search_input(&self) -> &Entity<TextArea> {
        &self.search_input
    }

    /// The "Open …" row's target at `index` of the search.
    pub(super) fn open_target(&self, index: usize) -> Option<&OpenTarget> {
        self.search.open_targets().get(index)
    }

    /// The "Show … in To review" row's target at `index` of the search.
    pub(super) fn tab_target(&self, index: usize) -> Option<&TabTarget> {
        self.search.tab_targets().get(index)
    }

    /// The pull request being fetched to be opened, while it is.
    pub(super) fn opening_target(&self) -> Option<&OpenTarget> {
        self.opening.as_ref().map(|opening| &opening.target)
    }

    pub(super) fn open_error(&self) -> Option<&SharedString> {
        self.open_error.as_ref()
    }

    /// Gives the keyboard back to the queue (its single keys), out of the search field.
    pub(super) fn focus_queue(&self, window: &mut Window) {
        self.focus.focus(window);
    }

    /// After the search picked something: the keys go back to the queue
    /// (so `v`, `]` and the like act on the diff), the query stays. Only
    /// while the search field has them.
    pub(super) fn leave_search_field(&self, window: &mut Window, cx: &Context<Self>) {
        if self.search_input.read(cx).is_focused(window) {
            self.focus_queue(window);
        }
    }

    pub(super) fn others_tab(&self) -> &OthersTab {
        &self.others_tab
    }

    pub(super) fn others_tab_mut(&mut self) -> &mut OthersTab {
        &mut self.others_tab
    }

    /// Whether `repo`'s group is folded in the sidebar as it shows now.
    pub(super) fn is_repository_collapsed(&self, repo: &RepoRef) -> bool {
        self.shown_folds().repositories.contains(repo)
    }

    /// Which folds the rows follow: the saved ones, or the search's while a
    /// query is typed.
    fn fold_set(&self) -> FoldSet {
        if self.search.query().is_empty() {
            FoldSet::Saved
        } else {
            FoldSet::Search
        }
    }

    /// The folds the rows follow now ([`Self::fold_set`]).
    fn shown_folds(&self) -> &CollapsedGroups {
        match self.fold_set() {
            FoldSet::Saved => &self.collapsed,
            FoldSet::Search => &self.search_collapsed,
        }
    }

    /// Starts the search's folds afresh, all open: a new search begins, or
    /// the query is cleared (the saved folds then show again).
    pub(super) fn reset_search_folds(&mut self) {
        self.search_collapsed = CollapsedGroups::default();
    }

    pub(super) fn rows(&self) -> &[QueueRow] {
        &self.rows
    }

    /// The pull request a standalone or opened row shows; `None` for other
    /// rows and for an index the lists no longer hold.
    pub(super) fn pull_request_of_row(&self, row: &QueueRow) -> Option<&PullRequest> {
        match row {
            QueueRow::PullRequest(index) => self.shown_list().get(*index),
            QueueRow::Opened(index) => self.lists.opened.get(*index),
            QueueRow::RepoHeader(_)
            | QueueRow::StackHeader(_)
            | QueueRow::Layer { .. }
            | QueueRow::OthersFilter(_)
            | QueueRow::NothingShown(_)
            | QueueRow::TabTarget(_)
            | QueueRow::OpenTarget(_)
            | QueueRow::OpenedHeader { .. }
            | QueueRow::NoMatches
            | QueueRow::PinnedHint => None,
        }
    }

    /// What `row`, showing `pull_request`, shows of its repository before
    /// its number (`FlatRepositoryNames::label`, for the row's placement).
    pub(super) fn repository_label_of(
        &self,
        row: &QueueRow,
        pull_request: &PullRequest,
    ) -> RowRepositoryLabel {
        RowPlacement::of(self.tab, row).map_or(RowRepositoryLabel::Hidden, |placement| {
            self.flat_repository_names
                .label(placement, &pull_request.repo)
        })
    }

    pub(super) fn selected_pull_request(&self) -> Option<&PullRequest> {
        self.selected.as_ref()
    }

    pub(super) fn refresh_status(&self) -> &RefreshStatus {
        &self.refresh_status
    }

    /// Progress of the in-flight refresh (`None` when idle).
    pub(super) fn refresh_progress(&self) -> Option<&RefreshProgress> {
        self.refresh_progress.as_ref()
    }

    /// Current sync/refresh problem to surface as a warning on the top bar
    /// Refresh button (`None` while a refresh is actively running or healthy).
    pub(super) fn sync_problem(&self) -> Option<String> {
        match &self.refresh_status {
            RefreshStatus::Refreshing => None,
            RefreshStatus::Failed(message) => Some(message.to_string()),
            RefreshStatus::Idle => self
                .others_tab
                .error()
                .map(|error| format!("Others: {error}")),
        }
    }

    /// Snapshot of GitHub API usage and rate-limit budgets for this session.
    pub(super) fn github_api_usage(&self) -> Option<qd_github::ApiUsageSnapshot> {
        self.services
            .github
            .as_ref()
            .ok()
            .map(|client| client.usage().snapshot())
    }

    /// The number of the stack layer being opened, while it is fetched.
    pub(super) fn opening_layer(&self) -> Option<u64> {
        self.opening_layer.as_ref().map(|opening| opening.number)
    }

    pub(super) fn layer_error(&self) -> Option<&SharedString> {
        self.layer_error.as_ref()
    }

    pub(super) fn sidebar_width(&self) -> f32 {
        self.sidebar_width
    }

    /// Sets the sidebar's width while its divider is dragged, and saves it.
    pub(super) fn set_sidebar_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.sidebar_width = width;
        UiStateRecorder::record_sidebar_width(cx, width);
        cx.notify();
    }

    /// Works out what the tabs show: which of others' pull requests the
    /// Others filters pass, then what the search finds; whether either changed.
    pub(super) fn update_shown_lists(&mut self) -> bool {
        let others_changed = self.others_tab.update_shown(&self.lists, unix_now());
        let search_changed = self.update_search();
        others_changed || search_changed
    }

    /// Works out the search's matches and "Open …" rows anew from the lists
    /// the tabs show; whether anything changed.
    pub(super) fn update_search(&mut self) -> bool {
        self.search.update(&SearchedLists {
            shown: ShownPullRequests {
                lists: &self.lists,
                others_shown: self.others_tab.shown(),
            },
            tab: self.tab,
            watched: self.others_tab.watched(),
            resolved: &self.resolved,
        })
    }

    /// Rebuilds the sidebar rows of the shown tab, keeping the list's
    /// scroll position (a list reset alone would jump to the top).
    pub(super) fn rebuild_rows(&mut self) {
        let scroll_top = self.queue_list.logical_scroll_top();

        // The search's "Show … in" and "Open …" rows first, then the Opened group.
        let mut rows: Vec<QueueRow> = (0..self.search.tab_targets().len())
            .map(QueueRow::TabTarget)
            .chain((0..self.search.open_targets().len()).map(QueueRow::OpenTarget))
            .collect();
        rows.extend(QueueRow::build_opened(
            self.search.opened(),
            self.shown_folds().opened,
        ));

        // Then the tab's own rows.
        let shown = self.shown_indexes();
        rows.extend(match self.tab {
            QueueTab::Authored | QueueTab::ReviewRequested => {
                QueueRow::build_matching(self.shown_list(), &shown, self.shown_folds(), &self.trees)
            }
            QueueTab::Others => QueueRow::build_others(
                self.shown_list(),
                &shown,
                &self.others_repositories(),
                self.shown_folds(),
                &self.trees,
            ),
            QueueTab::Pinned => QueueRow::build_pinned(&shown),
        });

        // A query with nothing at all to show in this tab says so; an empty
        // Pinned tab says how to pin.
        let is_searching = !self.search.query().is_empty();
        if is_searching && rows.is_empty() {
            rows.push(QueueRow::NoMatches);
        }
        if !is_searching && self.tab == QueueTab::Pinned && self.lists.pinned.is_empty() {
            rows.push(QueueRow::PinnedHint);
        }
        // The repository names the flat rows share between owners, for their labels.
        self.flat_repository_names = FlatRepositoryNames::of(
            rows.iter()
                .filter(|row| RowPlacement::of(self.tab, row) == Some(RowPlacement::Flat))
                .filter_map(|row| self.pull_request_of_row(row))
                .map(|pull_request| &pull_request.repo),
        );
        self.rows = rows;
        self.queue_list.reset(self.rows.len());
        self.queue_list.scroll_to(ListOffset {
            item_ix: scroll_top.item_ix.min(self.rows.len().saturating_sub(1)),
            offset_in_item: scroll_top.offset_in_item,
        });
    }

    /// The repositories the Others tab lists: every watched one, or while
    /// a query is typed only those with a match.
    fn others_repositories(&self) -> Vec<super::others_repository::OthersRepository> {
        let repositories = self.others_tab.repositories(&self.lists);
        match self.search.matches() {
            None => repositories,
            Some(matches) => {
                let others = self.others_tab.shown();
                repositories
                    .into_iter()
                    .filter(|repository| {
                        matches.others.iter().any(|&index| {
                            others
                                .get(index)
                                .is_some_and(|pull_request| pull_request.repo == repository.repo)
                        })
                    })
                    .collect()
            }
        }
    }

    /// Whether pull request `number` of `repo` asks for the viewer's review.
    pub(super) fn needs_review(&self, repo: &RepoRef, number: u64) -> bool {
        self.lists
            .review_requested
            .iter()
            .any(|pull_request| pull_request.number == number && &pull_request.repo == repo)
    }

    /// Whether the selected pull request is pull request `number` of `repo`.
    pub(super) fn is_selected(&self, repo: &RepoRef, number: u64) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|selected| selected.number == number && &selected.repo == repo)
    }

    /// Shows the list of `tab` and records it.
    pub(super) fn show_tab(&mut self, tab: QueueTab, cx: &mut Context<Self>) {
        self.startup_selection_pending = false;
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        // The "Open …" rows list the new tab's repositories first.
        self.update_search();
        self.rebuild_rows();
        self.scroll_to_selection();
        self.record_view_state(cx);
        self.backfill_diff_stats(cx);
        cx.notify();
    }

    /// Collapses or expands a repository's group in the sidebar (saved; while
    /// a query is typed, only for that search).
    pub(super) fn toggle_repository_group(&mut self, repo: &RepoRef, cx: &mut Context<Self>) {
        match self.fold_set() {
            FoldSet::Saved => {
                self.collapsed.toggle_repository(repo);
                UiStateRecorder::record_folded_groups(cx, self.collapsed.to_saved());
            }
            FoldSet::Search => self.search_collapsed.toggle_repository(repo),
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// Collapses or expands the Opened group in the sidebar (for this
    /// session; while a query is typed, only for that search).
    pub(super) fn toggle_opened_group(&mut self, cx: &mut Context<Self>) {
        match self.fold_set() {
            FoldSet::Saved => self.collapsed.toggle_opened(),
            FoldSet::Search => self.search_collapsed.toggle_opened(),
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// Collapses or expands a stack's group in the sidebar (saved; while a
    /// query is typed, only for that search).
    pub(super) fn toggle_stack_group(&mut self, key: &StackKey, cx: &mut Context<Self>) {
        match self.fold_set() {
            FoldSet::Saved => {
                self.collapsed.toggle_stack(key);
                UiStateRecorder::record_folded_groups(cx, self.collapsed.to_saved());
            }
            FoldSet::Search => self.search_collapsed.toggle_stack(key),
        }
        self.rebuild_rows();
        cx.notify();
    }
}

impl Render for ReviewQueue {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus_mode = self.detail.read(cx).is_focus_mode();
        let is_fullscreen = window.is_fullscreen();
        div()
            .key_context(REVIEW_QUEUE_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_show_authored))
            .on_action(cx.listener(Self::on_show_review_requested))
            .on_action(cx.listener(Self::on_show_others))
            .on_action(cx.listener(Self::on_show_pinned))
            .on_action(cx.listener(Self::on_toggle_pin))
            .on_action(cx.listener(Self::on_find_in_diff))
            .on_action(cx.listener(Self::on_find_pull_request))
            .on_action(cx.listener(Self::on_next_file))
            .on_action(cx.listener(Self::on_previous_file))
            .on_action(cx.listener(Self::on_mark_viewed_and_next))
            .on_action(cx.listener(Self::on_toggle_file_tree))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(|queue, _: &ToggleFocusMode, window, cx| {
                queue.toggle_focus_mode(window, cx);
            }))
            .on_action(cx.listener(Self::on_next_layer))
            .on_action(cx.listener(Self::on_previous_layer))
            .on_action(cx.listener(Self::on_toggle_stack_review))
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .bg(theme::background())
            .text_color(theme::text())
            .text_sm()
            .when(!focus_mode, |layout| layout.child(self.render_top_bar(cx)))
            .when(focus_mode && !is_fullscreen, |layout| {
                layout.pt(px(FOCUS_WINDOW_INSET))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(
                        !focus_mode && self.sidebar_visibility == PanelVisibility::Shown,
                        |panes| {
                            panes
                                .child(self.render_sidebar(window, cx))
                                .child(self.render_sidebar_handle(cx))
                        },
                    )
                    .child(self.detail.clone()),
            )
            .when(focus_mode, |layout| {
                layout.child(
                    div()
                        .absolute()
                        .right_2()
                        .when(is_fullscreen, gpui::Styled::bottom_2)
                        .when(!is_fullscreen, gpui::Styled::top_1)
                        .child(Self::render_focus_mode_toggle(true, false, cx)),
                )
            })
    }
}
