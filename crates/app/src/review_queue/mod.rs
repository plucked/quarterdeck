//! The main view: the viewer's own pull requests, those that request
//! their review, others' in watched repositories and the pinned ones
//! on the left (Mine, To review and Others tabs, grouped by repository and stack,
//! and the flat Pinned tab; narrowed by a search, with the pull requests
//! opened by number or link atop each), and the selected one in the detail
//! pane on the right. It opens
//! stack layers the detail asks for, and records the tab, selection and
//! detail scroll as UI state to restore them after a relaunch.
//!
//! Files:
//! - `review_queue.rs`: `ReviewQueue`, its state, the tabs and rows, and `Render`.
//! - `queue_refresh.rs`: the refresh: fetching, showing the lists, scheduling the next one.
//! - `fetch_queue_lists.rs`: the blocking reads behind a refresh: the cached lists, the viewer's own, others', their details.
//! - `queue_selection.rs`: selecting a pull request, taking a direct read into the selection, restoring the saved selection, recording the view state.
//! - `queue_trees.rs`: joins native memberships and repository-qualified branches, orders rows and resolves the selected path.
//! - `queue_stacks.rs`: the listed stacks' layers (cached, checked with GitHub), opening a stack's combined review.
//! - `layer_opening.rs`: opening a stack layer the detail asks for, fetched when it is in no list.
//! - `queue_actions.rs`: the queue's action handlers (tabs, files, layers, panels).
//! - `sidebar_rendering.rs`: renders the queue list, its tabs, its status line and repository headers.
//! - `pull_request_row_rendering.rs`: renders a standalone, opened or pinned pull request's sidebar row (`name#12` in the flat lists).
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
//! - `restore_candidate.rs`: `RestoreCandidate`, what looking for a saved selection found (it, a pin being read, nothing).
//! - `restore_phase.rs`: `RestorePhase`, which queue a saved selection is matched against.
//! - `queue_lists.rs`: `QueueLists`, the authored, review-requested, reviewed, others', opened and pinned lists.
//! - `hidden_branches.rs`: whether the hidden branch rules hide a pull request, and the lists without those.
//! - `others_tab.rs`: `OthersTab`, the Others tab's state: watched repositories, their filters, what passes, their order.
//! - `others_tab_actions.rs`: the queue's Others actions: open a filter, change it, follow the watched repositories.
//! - `others_filtering.rs`: whether a pull request passes an Others filter, and the chips' counts.
//! - `others_facet.rs`: `OthersFacet`, an Others filter's chip row (labels or authors) and its part of the filter.
//! - `others_filter_rendering.rs`: renders a repository's Others filter under its header.
//! - `open_filter_chips.rs`: `OpenFilterChips`, the open Others filter's chip rows, counted ahead of drawing.
//! - `chip_marks.rs`: `ChipMarks`, what an Others chip shows before its name (an avatar, a label color).
//! - `queue_row.rs`: `QueueRow`, a sidebar row (repository header, pull request, stack header, stack layer, "Open …", Opened group, no matches), and grouping.
//! - `row_placement.rs`: `RowPlacement`, whether a pull request row sits under its repository's header or in a flat list (Opened group, Pinned tab).
//! - `row_repository_label.rs`: `RowRepositoryLabel`, what a pull request row shows of its repository before its number (nothing, the name, owner and name).
//! - `flat_repository_names.rs`: `FlatRepositoryNames`, the names the shown flat rows hold under two owners, and the one decision of a row's `RowRepositoryLabel`.
//! - `repo_group.rs`: `RepoGroup`, what a repository's header shows.
//! - `stack_group.rs`: `StackGroup`, what a stack's header shows.
//! - `others_group.rs`: `OthersGroup`, an Others repository's count before its filter, and the filter's state.
//! - `others_repository.rs`: `OthersRepository`, a repository the Others tab shows, with its `OthersGroup`.
//! - `collapsed_groups.rs`: `CollapsedGroups`, the repositories and stacks folded in the sidebar.
//! - `stack_key.rs`: `StackKey`, a native stack or branch root within a repository.
//! - `selection_origin.rs`: `SelectionOrigin`, picked from a list, opened from a stack or by number, or finished here.
//! - `saved_selection_lookup.rs`: `SavedSelectionLookup`, where a selection saved before the relaunch is found.
//! - `queue_query.rs`: `QueueQuery`, the search field's text read as words or a pull request reference, and what it matches.
//! - `queue_search.rs`: `QueueSearch`, the search's query, each tab's matches, the matching opened pull requests and the "Open …" rows; `SearchedLists`, what it looks through.
//! - `search_matches.rs`: `SearchMatches`, each tab's pull requests matching the search, as indexes.
//! - `shown_pull_requests.rs`: `ShownPullRequests`, the one rule for which pull requests have a row (what a tab shows).
//! - `tab_target.rs`: `TabTarget`, a "Show owner/name#12 in To review" row: a pull request the query names that another tab shows.
//! - `resolved_target.rs`: `ResolvedTarget`, an "Open …" target opened this session and the pull request it turned out to be.
//! - `open_target.rs`: `OpenTarget`, a pull request an "Open …" row fetches, and which rows a reference offers.
//! - `queue_search_actions.rs`: the search field's events and cmd-k.
//! - `first_result.rs`: `FirstResult`, what Return in the search field opens.
//! - `cache_read_copy.rs`: `cache_read_copy`, caching a pull request just read by the list rule against its cached row (one lock), so a merge or close recorded here holds.
//! - `listed_copy.rs`: `listed_copy`, a list's copy of a known pull request that never undoes a merge or close known here; `copy_after_read`, the same rule for a direct read (the pins', the Opened group's, the selection's); `keep_known_states`, the same for whole fetched lists.
//! - `finished_state.rs`: `QueueLists::mark_finished`, a merge or close done here recorded on every copy of the pull request.
//! - `finished_copies.rs`: `FinishedCopies`, which of the opened and pinned lists a recorded finish changed.
//! - `opened_pull_requests.rs`: the rules of the Opened list (newest first, each once, at most 20, none a tab shows).
//! - `opening_plan.rs`: `OpeningPlan`, what opening a pull request does (select its row, select it in Opened, add it to Opened, fetch it).
//! - `pull_request_opening.rs`: opening a pull request by number or link, as its `OpeningPlan` says.
//! - `opened_group_actions.rs`: the Opened group's actions: selecting (and re-reading) one, removing one, reconciling after a refresh, saving the list.
//! - `opened_read_state.rs`: `OpenedReadState`, the session's re-reads of opened pull requests: the one in flight, the pull request it awaits, when each was last read.
//! - `opened_reread.rs`: `OpenedReread`, whether picking an opened pull request reads it again from GitHub.
//! - `pinned_pull_requests.rs`: the rules of the Pinned list (pin order, each once, at most 20, placeholders, a list's copy taken).
//! - `pin_storage.rs`: `PinStorage`, whether the pins may change and be saved this session (not when the saved pins did not read).
//! - `pin_toggle.rs`: `PinToggle`, what pinning or unpinning does (pin, unpin, refused at the cap of 20).
//! - `pin_placeholder.rs`: `pin_placeholder`, the stand-in for a pin whose cached row is gone.
//! - `pinned_reread.rs`: `PinnedReread`, which pins a refresh reads again (in no list, not merged; nothing while throttled).
//! - `pinned_pull_request_source.rs`: `PinnedPullRequestSource`, where reading the pins asks (GitHub; recorded answers in tests).
//! - `pinned_read_state.rs`: `PinnedReadState`, the session's reading of the pins: the read in flight, the pins it awaits, those GitHub did not find.
//! - `read_pinned.rs`: `read_pinned`, the blocking read of those pins and their branches, and `PinnedReading`, what it brought.
//! - `pinned_actions.rs`: pinning and unpinning (a row's pin, `p`), saving the pins, the pins' read after a refresh.
//! - `after_unpin.rs`: `AfterUnpin`, where an unpinned pull request goes (stays shown, back to Opened, gone when a placeholder).
//! - `pin_button.rs`: a row's pin button and `PinMark`, whether its pull request is pinned.
//! - `pinned_tab_rendering.rs`: renders a pin not read yet and the empty Pinned tab's hint.
//! - `tests/`: scenario tests of the queue in a window (the search field, the Opened group, the pins).
//! - `search_rendering.rs`: renders the search field, the "Show … in To review" and "Open …" rows and the note of a tab with nothing to show for the query.
//! - `opened_group_rendering.rs`: renders the Opened group's header.

#[cfg(test)]
mod tests;

mod activation_refresh;
mod after_unpin;
mod cache_read_copy;
mod chip_marks;
mod collapsed_groups;
mod fetch_queue_lists;
mod finished_copies;
mod finished_state;
mod first_result;
mod flat_repository_names;
mod focus_mode_toggle;
mod github_access;
mod hidden_branches;
mod layer_opening;
mod listed_copy;
mod open_filter_chips;
mod open_target;
mod opened_group_actions;
mod opened_group_rendering;
mod opened_pull_requests;
mod opened_read_state;
mod opened_reread;
mod opening_plan;
mod others_facet;
mod others_filter_rendering;
mod others_filtering;
mod others_group;
mod others_repository;
mod others_tab;
mod others_tab_actions;
mod panel_toggle;
mod pin_button;
mod pin_placeholder;
mod pin_storage;
mod pin_toggle;
mod pinned_actions;
mod pinned_pull_request_source;
mod pinned_pull_requests;
mod pinned_read_state;
mod pinned_reread;
mod pinned_tab_rendering;
mod pull_request_opening;
mod pull_request_row_rendering;
mod queue_actions;
mod queue_lists;
mod queue_query;
mod queue_refresh;
mod queue_row;
mod queue_search;
mod queue_search_actions;
mod queue_selection;
mod queue_stacks;
mod queue_trees;
mod read_pinned;
mod refresh_follow_up;
mod refresh_outcome;
mod refresh_schedule;
mod refresh_status;
mod refresh_throttle;
mod refreshed_version;
mod repo_group;
mod resolved_target;
mod restore_candidate;
mod restore_phase;
mod review_queue;
mod review_verdict_badge;
mod row_placement;
mod row_repository_label;
mod saved_selection_lookup;
mod search_matches;
mod search_rendering;
mod selection_after_refresh;
mod selection_origin;
mod selection_restore;
mod shown_pull_requests;
mod sidebar_rendering;
mod stack_group;
mod stack_key;
mod stack_row_rendering;
mod startup_selection;
mod tab_target;
mod top_bar_rendering;

pub use review_queue::ReviewQueue;
pub use top_bar_rendering::{TOP_BAR_HEIGHT, TRAFFIC_LIGHT_HEIGHT};
