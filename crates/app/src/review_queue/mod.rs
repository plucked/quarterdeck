//! The main view: the viewer's own pull requests, those that request
//! their review, and others' in watched repositories
//! on the left (Mine, To review and Others tabs, grouped by repository and stack), and the selected one in the
//! detail pane on the right. It opens
//! stack layers the detail asks for, and records the tab, selection and
//! detail scroll as UI state to restore them after a relaunch.
//!
//! Files:
//! - `review_queue.rs`: `ReviewQueue`, its state, the tabs and rows, and `Render`.
//! - `queue_refresh.rs`: the refresh: fetching, showing the lists, scheduling the next one.
//! - `fetch_queue_lists.rs`: the blocking reads behind a refresh: the cached lists, the viewer's own, others', their details.
//! - `queue_selection.rs`: selecting a pull request, restoring the saved selection, recording the view state.
//! - `queue_trees.rs`: joins native memberships and repository-qualified branches, orders rows and resolves the selected path.
//! - `queue_stacks.rs`: the listed stacks' layers (cached, checked with GitHub), opening a stack's combined review.
//! - `layer_opening.rs`: opening a stack layer the detail asks for, fetched when it is in no list.
//! - `queue_actions.rs`: the queue's action handlers (tabs, files, layers, panels).
//! - `sidebar_rendering.rs`: renders the queue list, its tabs, its status line and repository headers.
//! - `pull_request_row_rendering.rs`: renders a standalone pull request's sidebar row.
//! - `stack_row_rendering.rs`: renders a stack's header and its layer rows in the sidebar.
//! - `review_verdict_badge.rs`: `ReviewVerdictBadge`, the viewer's latest review verdict as a small round mark on a row.
//! - `top_bar_rendering.rs`: the bar across the window's top (panel toggles, refresh and the app's name) and its height, `TOP_BAR_HEIGHT`, which places the traffic lights.
//! - `panel_toggle.rs`: `PanelToggle`, the top bar's icon button showing or hiding a side panel.
//! - `focus_mode_toggle.rs`: the icon button for entering or leaving Focus Mode.
//! - `refresh_status.rs`: `RefreshStatus`, the state of the queue's refresh.
//! - `refresh_schedule.rs`: `RefreshSchedule`, when the queue refreshes on its own.
//! - `activation_refresh.rs`: `ActivationRefresh`, whether a window activation refreshes.
//! - `selection_after_refresh.rs`: decides what stays selected when the queue is replaced.
//! - `refresh_follow_up.rs`: `RefreshFollowUp`, what a finished refresh asks GitHub next: the listed stacks, the shown pull request's commits, both or nothing.
//! - `refresh_throttle.rs`: `RefreshThrottle`, whether GitHub throttled a refresh and how long the schedule holds back.
//! - `refreshed_version.rs`: `RefreshedVersion`, whether the running refresh brought the selection a newer `updated_at`.
//! - `github_access.rs`: `GitHubAccess`, whether GitHub may be asked now (a client, not throttled).
//! - `refresh_outcome.rs`: `RefreshOutcome`, whether a refresh succeeded.
//! - `selection_restore.rs`: decides how a selection saved before a relaunch is restored.
//! - `startup_selection.rs`: chooses the first Mine stack or standalone PR when launch has no selection.
//! - `restore_phase.rs`: `RestorePhase`, which queue a saved selection is matched against.
//! - `queue_lists.rs`: `QueueLists`, the authored, review-requested, reviewed and others' lists.
//! - `hidden_branches.rs`: whether the hidden branch rules hide a pull request, and the lists without those.
//! - `others_tab.rs`: `OthersTab`, the Others tab's state: watched repositories, their filters, what passes, their order.
//! - `others_tab_actions.rs`: the queue's Others actions: open a filter, change it, follow the watched repositories.
//! - `others_filtering.rs`: whether a pull request passes an Others filter, and the chips' counts.
//! - `others_facet.rs`: `OthersFacet`, an Others filter's chip row (labels or authors) and its part of the filter.
//! - `others_filter_rendering.rs`: renders a repository's Others filter under its header.
//! - `open_filter_chips.rs`: `OpenFilterChips`, the open Others filter's chip rows, counted ahead of drawing.
//! - `chip_marks.rs`: `ChipMarks`, what an Others chip shows before its name (an avatar, a label color).
//! - `queue_row.rs`: `QueueRow`, a sidebar row (repository header, pull request, stack header, stack layer), and grouping.
//! - `repo_group.rs`: `RepoGroup`, what a repository's header shows.
//! - `stack_group.rs`: `StackGroup`, what a stack's header shows.
//! - `others_group.rs`: `OthersGroup`, an Others repository's count before its filter, and the filter's state.
//! - `others_repository.rs`: `OthersRepository`, a repository the Others tab shows, with its `OthersGroup`.
//! - `collapsed_groups.rs`: `CollapsedGroups`, the repositories and stacks folded in the sidebar.
//! - `stack_key.rs`: `StackKey`, a native stack or branch root within a repository.
//! - `selection_origin.rs`: `SelectionOrigin`, picked from a list or opened from a stack.

mod activation_refresh;
mod chip_marks;
mod collapsed_groups;
mod fetch_queue_lists;
mod focus_mode_toggle;
mod github_access;
mod hidden_branches;
mod layer_opening;
mod open_filter_chips;
mod others_facet;
mod others_filter_rendering;
mod others_filtering;
mod others_group;
mod others_repository;
mod others_tab;
mod others_tab_actions;
mod panel_toggle;
mod pull_request_row_rendering;
mod queue_actions;
mod queue_lists;
mod queue_refresh;
mod queue_row;
mod queue_selection;
mod queue_stacks;
mod queue_trees;
mod refresh_follow_up;
mod refresh_outcome;
mod refresh_schedule;
mod refresh_status;
mod refresh_throttle;
mod refreshed_version;
mod repo_group;
mod restore_phase;
mod review_queue;
mod review_verdict_badge;
mod selection_after_refresh;
mod selection_origin;
mod selection_restore;
mod sidebar_rendering;
mod stack_group;
mod stack_key;
mod stack_row_rendering;
mod startup_selection;
mod top_bar_rendering;

pub use review_queue::ReviewQueue;
pub use top_bar_rendering::{TOP_BAR_HEIGHT, TRAFFIC_LIGHT_HEIGHT};
