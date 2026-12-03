//! The right pane: the shown pull request's header, description and changed
//! files as one virtualized list, so scrolling costs the same for a
//! one-line change as for a hundred files. For a stacked pull request it
//! shows one layer or several layers combined. Owns
//! loading the files (with progress), building and coloring their diffs, the
//! diff settings and each file's viewed and collapsed state; the review
//! (GitHub's conversations and the user's comments under their lines, and
//! submitting or copying them); the AI-written brief in place of the diff;
//! and the side panel's Files, Review, Actions (merge, close) and Checks tabs.
//!
//! Files:
//! - `tests/`: interaction scenarios for diff Find, split comment anchors, comments on revealed lines (and GitHub file comments beyond the patch), conversation cards, Comment now and the prompt filter's result.
//! - `review_publication_gate.rs`: nonblocking arbitration of cancellation and durable publication.
//! - `review_run_id.rs`: unique identities for concurrent review agent generations.
//! - `review_agent_task.rs`: generation identity, snapshot and cancellation owned by a live task.
//! - `focus_drawer.rs`: Interactive Files controls and background content indexing, owned by one detail pane.
//! - `focus_drawer_rendering.rs`: focus drawer rendering
//! - `open_drawer.rs`: `OpenDrawer`, which drawer is open under the Files search row.
//! - `file_search.rs`: The query and its derived matches; empty queries admit all files.
//! - `search_scope.rs`: The data searched by the Files field.
//! - `content_match.rs`: A matching line in a complete source file, with a one-based line number.
//! - `file_search_match.rs`: A file's ranked path match or bounded content snippets.
//! - `file_search_actions.rs`: file search actions
//! - `file_search_rendering.rs`: file search rendering
//! - `search_content_job.rs`: Reads complete texts at the loaded revision, using content-addressed cache entries first.
//! - `search_content_result.rs`: One file's indexing outcome. A stopping error ends requests without hiding partial results.
//! - `search_preview.rs`: A bounded excerpt of complete source around a selected content-search match.
//! - `review_walkthrough.rs`: Derived plan navigation, rebuilt on data changes rather than during rendering.
//! - `walkthrough_actions.rs`: walkthrough actions
//! - `walkthrough_rendering.rs`: Virtualized buckets, actions and wrapped review guidance.
//! - `walkthrough_item_rendering.rs`: File and group stops with icons and wrapped item guidance.
//! - `group_overview_rendering.rs`: Single-file and grouped step guidance with ordered inline diffs.
//! - `guided_review_rendering.rs`: the standalone guided workspace and creation state.
//! - `group_diff.rs`: Independent file disclosures, diff rows and scroll for a group.
//! - `group_diff_actions.rs`: Group disclosures and derived diff refresh.
//! - `navigation_file_target.rs`: Navigation versus inline disclosure for shared file rows.
//! - `walkthrough_row.rs`: A small row of the virtualized plan; content lives in prepared buckets and files.
//! - `walkthrough_bucket.rs`: A saved bucket mapped to the currently loaded files, plus its progress.
//! - `walkthrough_item.rs`: One prepared stop: its ordered current file indexes and derived progress.
//! - `walkthrough_item_id.rs`: The bucket and item positions of one stop in the prepared walkthrough.
//! - `viewed_actions.rs`: viewed actions
//! - `viewed_change.rs`: A bulk action's original mark and fold, bound to the exact patch for Undo.
//! - `pull_request_detail.rs`: `PullRequestDetail`, the view's state, what it shows and its accessors.
//! - `show_change.rs`: `ShowChange`, what showing a pull request changes after the one shown before.
//! - `file_loading.rs`: loading the review target's files, marks, notes and stored brief in the background.
//! - `syntax_highlighting.rs`: coloring the loaded diffs in batches, and applying changed diff settings.
//! - `highlighted_diff.rs`: `HighlightedDiff`, the syntax colors worked out for one diff.
//! - `row_rebuilding.rs`: building the rows again (all, or one file's) and keeping the scroll position.
//! - `scroll_anchor.rs`: `ScrollAnchor`, where the list scrolls after a rebuild.
//! - `stack_actions.rs`: the stack: loading its layers, the review mode, the combined range, moving between layers, the Checks tab's target.
//! - `stack_state.rs`: `StackState`, the shown pull request's stack: its layers, their load and error, the combined range's start.
//! - `file_navigation.rs`: the current file, moving between files, collapsing and marking them viewed, sideways scrolling.
//! - `file_direction.rs`: `FileDirection`, next or previous (file or stack layer).
//! - `file_tree_actions.rs`: the side panel and its file tree: showing it, the filter, folders, showing a file in it.
//! - `diff_find.rs`: `DiffFind`, the open Find bar over every file of the shown diff, and its running `DiffFindSearch`.
//! - `diff_find_matches.rs`: `DiffFindMatches`, the occurrences in the displayed code of every searched file, in diff order.
//! - `diff_find_scope.rs`: `DiffFindScope`, the shown files in order with their diffs and the layout.
//! - `scoped_file.rs`: `ScopedFile`, one file Find searches and the diff it shows.
//! - `diff_find_order.rs`: `DiffFindOrder`, an occurrence's place in its file's diff (hunk, row, column, byte).
//! - `diff_find_place.rs`: `DiffFindPlace`, where the reader is, to start a search from.
//! - `place_in_file.rs`: `PlaceInFile`, where in one file (start, a row, end), from a row of its rows.
//! - `diff_find_reveal.rs`: `DiffFindReveal`, how far Find goes to show a match (typing never unfolds).
//! - `diff_find_start.rs`: `DiffFindStart`, which match a finished search selects and whether the diff scrolls.
//! - `diff_find_end.rs`: `DiffFindEnd`, the only reasons the Find bar closes.
//! - `diff_find_actions.rs`, `diff_find_rendering.rs`: finding, highlighting and navigating matches, expanding a collapsed file to show one.
//! - `diff_selection_actions.rs`: selecting code in the diff with the mouse and copying it.
//! - `row_rendering.rs`: renders the pane's layout and each diff row.
//! - `row_height_estimate.rs`: where each row starts, estimated without layout, for the scrollbar.
//! - `sticky_header_rendering.rs`: the sticky row for pull request identity, view tabs and metadata, with the full title and branches on hover.
//! - `summary_rendering.rs`: the PR's Markdown description in its own scrollable Summary tab.
//! - `sticky_file_header.rs`: pins the top file's header while its diff scrolls underneath.
//! - `side_panel_rendering.rs`: the side panel: its divider, its tabs and the shown tab.
//! - `file_tree_rendering.rs`: the side panel's Files tab: progress, folders and files.
//! - `filter_rendering.rs`: the filter: viewed switch, kind and type chip rows, summary.
//! - `detail_row.rs`: `DetailRow`, one row of the list.
//! - `detail_row_list.rs`: `DetailRowList`, the rows in order and each file's row range.
//! - `detail_content.rs`: `DetailContent`, what the row list is built from.
//! - `detail_event.rs`: `DetailEvent`, what the view tells its owner.
//! - `layer_request.rs`: `LayerRequest`, a stack layer to show, with its place in the stack.
//! - `diff_selection.rs`: `DiffSelection`, a text selection in one code column of the diff.
//! - `selected_comment_range.rs`: a drag selection mapped to lines shown together, which a comment can take.
//! - `selected_diff_text.rs`: the code a selection covers, as copied.
//! - `selection_granularity.rs`: `SelectionGranularity`, what a press selects by its click count.
//! - `parsed_description.rs`: `ParsedDescription`, the description of one version, parsed once.
//! - `changed_rows.rs`: `ChangedRows`, the part of a file's rows a rebuild changed.
//! - `changed_files.rs`: `ChangedFiles`, the load state of the files.
//! - `fetch_changed_files.rs`: gets a pull request's files from the cache, asking GitHub as little as possible.
//! - `commit_check.rs`: `CommitCheck`, whether a load asks for the commits although the cache is current for `updated_at`.
//! - `revision_recheck.rs`: `RevisionRecheck`, what a queue refresh's re-check of the shown commits does now.
//! - `recheck_facts.rs`: `RecheckFacts`, what that decision is made from.
//! - `recheck_status.rs`: `RecheckStatus`, whether a re-check waits, or stopped for a pull request GitHub says is gone, and how it moves on a success or a failure.
//! - `recheck_failure.rs`: `RecheckFailure`, whether a failed check (404 or 410) stops the re-checks.
//! - `file_set_update.rs`: `FileSetUpdate`, whether cached files are confirmed or refetched.
//! - `loaded_file.rs`: `LoadedFile`, a changed file with its built diff, colors and sizes.
//! - `diff_size.rs`: `DiffSize` (small, large, very large) and its thresholds `LARGE_DIFF_LINES` and `HUGE_DIFF_LINES`.
//! - `file_tree_state.rs`: `FileTreeState`, the file tree panel's tree, filter, folders and rows.
//! - `folder_viewed_state.rs`: `FolderViewedState`, none, some or all of a folder viewed.
//! - `folder_summary.rs`: `FolderSummary`, a folder's changed lines, file count, heat and viewed state for its tree row.
//! - `line_counts.rs`: `LineCounts`, lines added and removed.
//! - `file_review_state.rs`: `FileReviewState`, which files are viewed and collapsed, how each starts (`StartingFold`) and which folds are the Large diffs setting's.
//! - `large_diff_refolding.rs`: `PullRequestDetail::refold_large_diffs`, the open review following a change of the Large diffs setting.
//! - `viewed_toggle.rs`: `ViewedToggle`, what toggling a viewed checkbox did, and the same mark as GitHub sets it.
//! - `viewed_mark_destination.rs`: `ViewedMarkDestination`, whether a viewed mark also goes to GitHub, and why not.
//! - `viewed_mark_recording.rs`: `PullRequestDetail::viewed_mark_destination` (where marks go now) and `record_viewed_toggles`, which saves one action's viewed marks and queues them for GitHub together when decided.
//! - `load_progress.rs`: `LoadProgress`, how far loading the files has come.
//! - `batch_progress.rs`: `BatchProgress`, how many of the syntax coloring's batches are done.
//! - `review_target.rs`: `ReviewTarget`, one layer or a combined range of stack layers.
//! - `fetch_combined_files.rs`: gets a combined range's files from the cache or one diff download.
//! - `review_pane.rs`: `ReviewPane`, the detail's review state: comments, cards, editor, tab.
//! - `review_comments.rs`: `ReviewComments`, GitHub's conversations and the user's notes, as cards.
//! - `comment_card.rs`: `CommentCard`, one card of comments: a GitHub conversation or a note.
//! - `placed_card.rs`: `PlacedCard`, a card with the file and line it goes under.
//! - `comment_placement.rs`: `CommentPlacement`, which line each card and the composer go under.
//! - `diff_line_ref.rs`: `DiffLineRef`, one line of a loaded file's diff, by file, side and number.
//! - `lines_to_reveal.rs`: `lines_to_reveal`, the hidden lines Show in file reveals for a card under the file header, with a few around them.
//! - `card_place.rs`: `CardPlace`, whether a comment card's row sits under its line or under the file header.
//! - `card_reveal.rs`: `CardReveal`, what Show in file does for a card under the file header (its line, the lines to reveal), worked out for every card with the comment layout and after a reveal, so drawing only reads it.
//! - `thread_label.rs`: `ThreadLabel`, what a GitHub conversation's card says about its lines: a file comment's linked lines, or the line of one the diff does not show; `outdated_badge`, its Outdated badge (with the line it was on for a line conversation only).
//! - `comment_range.rs`: `CommentRange`, the lines the comment being written is about.
//! - `patch_coverage.rs`: `PatchCoverage`, whether a comment's lines lie in one hunk of GitHub's patch or beyond it: the one decision every GitHub comment follows.
//! - `file_comment_links.rs`: `FileCommentLinks`, the repository and shown commits a file comment's link to its lines is written and read back against.
//! - `file_comment_lines.rs`: `FileCommentLines` and `LinkedCommit`, the lines a file comment read back links, and where its card sits.
//! - `github_placement.rs`: `GitHubPlacement`, how a GitHub comment on lines goes: a line conversation, a file comment linking them at the shown head, or nothing (without the full head; old-side lines ending on a removed line); the composer's notice and `refusal`.
//! - `head_lines.rs`: `HeadLines`, the head lines lines of a file stand for: new-side lines themselves, old-side ones their new-side twins (`LoadedFile::unchanged_new_number`), none when an end is a removed line.
//! - `comment_scope.rs`: `CommentScope`, whether GitHub's comments show with the local notes.
//! - `composer_opening.rs`: `ComposerOpening`, a new comment or stretching the open one.
//! - `comment_editor.rs`: `CommentEditor`, the comment being written and what it is for.
//! - `comment_now.rs`: `CommentNow`, whether the open editor offers Comment now / Reply now (posting right away, outside the review) and whether it can be used.
//! - `comment_now_facts.rs`: `CommentNowFacts`, what that decision is made from.
//! - `comment_now_block.rs`: `CommentNowBlock`, why Comment now shows but cannot be used yet.
//! - `github_connection.rs`: `GitHubConnection`, whether a GitHub client exists.
//! - `conversations_read.rs`: `ConversationsRead`, how far GitHub's conversations are read and whether the viewer has a pending review.
//! - `single_comment_kind.rs`: `SingleCommentKind`, a comment or a reply posted right away, with its labels and hints.
//! - `single_post_activity.rs`: `SinglePostActivity`, whether a single comment is being posted, from the open editor or another.
//! - `single_comment.rs`: `SingleComment`, the one comment or reply posted right away, and its request.
//! - `single_comment_post.rs`: `SingleCommentPost`, a single comment on its way to GitHub, in a slot nothing else replaces, with the draft to keep should it fail.
//! - `single_post_failure.rs`: `SinglePostFailure`, why a single comment was not posted (or may not have been), and `certainty`: refusals before sending, else `FailureCertainty::of` its error.
//! - `failure_certainty.rs`: `FailureCertainty`, whether GitHub may have carried out a write whose request failed (a single comment, a review submission's part): `FailureCertainty::of(error)`, the one classification of a GitHub error as a clear refusal or unclear.
//! - `read_after_failure.rs`: `ReadAfterFailure`, whether the conversations are read again after a failed single comment, gated, plainly or not at all.
//! - `failed_post_check.rs`: `FailedPostCheck`, the re-read after an unclear failure, which Comment now waits for.
//! - `post_report.rs`: `PostReport`, what the editor's line says about its Comment now: outcome, may-have-been-posted warning, and the check it waits for.
//! - `post_outcome.rs`: `PostOutcome`, what the editor says became of its Comment now: failed, or posted with later changes kept.
//! - `single_comment_actions.rs`: Comment now / Reply now: deciding, posting, and taking in GitHub's answer.
//! - `operation_status.rs`: `OperationStatus`, how the last review or pull request action went, and its line.
//! - `side_panel_tab.rs`: `SidePanelTab`, files, review, actions or checks.
//! - `review_actions.rs`: where new comments go, which cards show and where, starting the review over.
//! - `comment_editing.rs`: the comment editor: opening it on a line, a reply or an edit, saving and closing it.
//! - `github_review_actions.rs`: the GitHub review: loading the conversations, editing them on GitHub, submitting.
//! - `collected_submission.rs`: `CollectedSubmission`, the review to submit made from the drafts, each placed on its lines or its file.
//! - `submission_progress.rs`: `SubmissionProgress`, what a review submission put on GitHub so far (a pending review it started, the comments taken into one).
//! - `submission_failure.rs`: `SubmissionFailure`, how a review submission failed (refused, or unclear by `FailureCertainty::of`) with what it left on GitHub (`LeftOnGitHub`), and the status line saying so.
//! - `local_note_actions.rs`: Claude session picker creation and the user's notes: adding, deleting, copying the local ones for an agent, finding one in the diff.
//! - `side_panel_actions.rs`: the side panel's tab, the review's verdict, summary and comment destination.
//! - `lines_label.rs`: `lines_label`, the lines a comment is about (`Line 42`, `Lines 40–42`).
//! - `local_review_export.rs`: the local notes as Markdown for an agent.
//! - `comment_card_rendering.rs`: the comment cards and the composer in the diff.
//! - `review_panel_rendering.rs`: the side panel's review tab.
//! - `destination_switch_rendering.rs`: the GitHub / Local switch of where new comments go.
//! - `thread_resolution.rs`: `ThreadResolution`, resolving or reopening a GitHub conversation.
//! - `thread_link.rs`: `thread_link`, a GitHub conversation's link (its first comment's `https://` page).
//! - `thread_link_copying.rs`: copying a conversation's link, and the copy-link button's short confirmation.
//! - `copied_thread_link.rs`: `CopiedThreadLink`, the conversation whose link was just copied, with the timer ending that.
//! - `action_panel.rs`: `ActionPanel`, the merge or close panel's options, choices and progress.
//! - `pull_request_actions.rs`: merging (also as admin), closing and deleting the branch on GitHub.
//! - `action_panel_rendering.rs`: the side panel's Actions tab: Merge… and Close…, and the open panel.
//! - `activity_rendering.rs`: the app-title activity LED, progress line and loading card.
//! - `context_expansion.rs`: revealing unchanged lines around hunks (the gap bars, and Show in file for a card under the file header): fetching the file's text, rebuilding its rows.
//! - `fetch_file_text.rs`: gets a file's text after the change from the cache by blob SHA, else from GitHub.
//! - `context_loads.rs`: `ContextLoads`, the file texts being fetched and their tasks.
//! - `detail_mode.rs`: `DetailMode`, the summary, diff, guided review or brief in the main column.
//! - `detail_mode_switch.rs`: the view tabs with a stack's Layer / Combined inside the selected diff tab (range details on hover).
//! - `detail_mode_actions.rs`: separate review surfaces, their navigation and retained step selection.
//! - `brief_pane_tests.rs`: retained saved briefs, stale completion and publication/cancellation regression cases.
//! - `brief_pane.rs`: `BriefPane`, the briefs written this session, the run in flight, the brief's rows.
//! - `brief_key.rs`: `BriefKey`, which brief: a pull request and review target.
//! - `brief_row.rs`: `BriefRow`, one row of the brief's list.
//! - `run_cancel.rs`: `RunCancel`, kills the agent process when the run is dropped.
//! - `brief_job.rs`: `BriefJob`, one brief's background run: checkout, agent, checks, storing.
//! - `pending_brief.rs`, `pending_guided_review.rs`: completed drafts retained for local save retries.
//! - `review_job_error.rs`: generation failures and recoverable publication failures.
//! - `review_save_actions.rs`: retrying completed drafts without another model run.
//! - `brief_code.rs`: `BriefCode`, the shallow checkout of the head commit a brief's agent reads (or why there is none).
//! - `smart_filter_state.rs`, `smart_filter_actions.rs`, `smart_filter_job.rs`: saved guided reviews and their agent run.
//! - `prompt_filter_state.rs`: `PromptFilterState`, the Files drawer's prompt filter: instruction check, model, run, failure and result.
//! - `prompt_filter_actions.rs`: opening the prompt filter drawer, starting, following and cancelling a run, applying or dismissing its result.
//! - `prompt_filter_job.rs`: `PromptFilterJob`, one run's prompt and Claude process, on the background executor.
//! - `prompt_filter_task.rs`: `PromptFilterTask`, the run in flight with its id, snapshot, candidates and cancel guard.
//! - `prompt_filter_snapshot.rs`: `PromptFilterSnapshot`, the scope and commits a run or result was made for.
//! - `prompt_filter_start.rs`: `PromptFilterStart`, whether a click on Filter starts a run, or why not.
//! - `prompt_filter_result.rs`: `PromptFilterResult`, a finished run's matches waiting for the reviewer, and which files applying marks.
//! - `prompt_filter_rendering.rs`: the prompt filter drawer: instruction, model, Filter, progress, failure, matches.
//! - `instruction_check.rs`: `InstructionCheck`, whether the typed instruction is empty, fits or is too long.
//! - `candidate_file.rs`: `CandidateFile`, an unviewed file a run judges, with its index and fingerprint.
//! - `matched_file.rs`: `MatchedFile`, a file a run matched, with its reason, and where it is loaded now.
//! - `brief_actions.rs`: writing a brief with Claude Code and cancelling it, its pages and reader.
//! - `brief_handlers.rs`: `detail_brief_handlers`, what the brief's links and buttons do in the detail, and its report host.
//! - `studio_request.rs`: `studio_request`, what the agent is told about the shown pull request and its files.
//! - `change_diff_of.rs`: `change_diff_of`, the loaded patches as one unified diff for the agent's workspace.
//! - `file_lookup.rs`: `file_index_of`, the loaded file an anchor's path names; the loaded files as the brief's `BriefDiffs`.
//! - `brief_pane_rendering.rs`: the brief's rows in the main column, drawn by `brief_view`.

mod action_panel;
mod action_panel_rendering;
mod activity_rendering;
mod batch_progress;
mod brief_actions;
mod brief_code;
mod brief_handlers;
mod brief_job;
mod brief_key;
mod brief_pane;
mod brief_pane_rendering;
#[cfg(test)]
mod brief_pane_tests;
mod brief_row;
mod candidate_file;
mod card_place;
mod card_reveal;
mod change_diff_of;
mod changed_files;
mod changed_rows;
mod collected_submission;
mod comment_card;
mod comment_card_rendering;
mod comment_editing;
mod comment_editor;
mod comment_now;
mod comment_now_block;
mod comment_now_facts;
mod comment_placement;
mod comment_range;
mod comment_scope;
mod commit_check;
mod composer_opening;
mod context_expansion;
mod context_loads;
mod conversations_read;
mod copied_thread_link;
mod destination_switch_rendering;
mod detail_content;
mod detail_event;
mod detail_mode;
mod detail_mode_actions;
mod detail_mode_switch;
mod detail_row;
mod detail_row_list;
mod diff_find;
mod diff_find_actions;
mod diff_find_end;
mod diff_find_matches;
mod diff_find_order;
mod diff_find_place;
mod diff_find_rendering;
mod diff_find_reveal;
mod diff_find_scope;
mod diff_find_start;
mod diff_line_ref;
mod diff_selection;
mod diff_selection_actions;
mod diff_size;
mod failed_post_check;
mod failure_certainty;
mod fetch_changed_files;
mod fetch_combined_files;
mod fetch_file_text;
mod file_comment_lines;
mod file_comment_links;
mod file_direction;
mod file_loading;
mod file_lookup;
mod file_navigation;
mod file_review_state;
mod file_set_update;
mod file_tree_actions;
mod file_tree_rendering;
mod file_tree_state;
mod filter_rendering;
mod folder_summary;
mod folder_viewed_state;
mod github_connection;
mod github_placement;
mod github_review_actions;
mod highlighted_diff;
mod instruction_check;
mod large_diff_refolding;
mod layer_request;
mod line_counts;
mod lines_label;
mod lines_to_reveal;
mod load_progress;
mod loaded_file;
mod local_note_actions;
mod local_review_export;
mod matched_file;
mod operation_status;
mod parsed_description;
mod patch_coverage;
mod pending_brief;
mod pending_guided_review;
mod place_in_file;
mod placed_card;
mod post_outcome;
mod post_report;
mod prompt_filter_actions;
mod prompt_filter_job;
mod prompt_filter_rendering;
mod prompt_filter_result;
mod prompt_filter_snapshot;
mod prompt_filter_start;
mod prompt_filter_state;
mod prompt_filter_task;
mod pull_request_actions;
mod pull_request_detail;
mod review_actions;
mod review_comments;
mod review_job_error;
mod review_pane;
mod review_panel_rendering;
mod review_save_actions;
mod scoped_file;

mod read_after_failure;
mod recheck_facts;
mod recheck_failure;
mod recheck_status;
mod review_agent_task;
mod review_publication_gate;
mod review_run_id;
mod review_target;
mod revision_recheck;
mod row_height_estimate;
mod row_rebuilding;
mod row_rendering;
mod run_cancel;
mod scroll_anchor;
mod selected_comment_range;
mod selected_diff_text;
mod selection_granularity;
mod show_change;
mod side_panel_actions;
mod side_panel_rendering;
mod side_panel_tab;
mod single_comment;
mod single_comment_actions;
mod single_comment_kind;
mod single_comment_post;
mod single_post_activity;
mod single_post_failure;
mod smart_filter_actions;
mod smart_filter_job;
mod smart_filter_state;
mod stack_actions;
mod stack_state;
mod sticky_file_header;
mod sticky_header_rendering;
mod studio_request;
mod submission_failure;
mod submission_progress;
mod summary_rendering;
mod syntax_highlighting;
mod thread_label;
mod thread_link;
mod thread_link_copying;
mod thread_resolution;
mod viewed_mark_destination;
mod viewed_mark_recording;
mod viewed_toggle;

#[cfg(test)]
mod tests;

pub use detail_event::DetailEvent;
pub use diff_size::{HUGE_DIFF_LINES, LARGE_DIFF_LINES};
pub use layer_request::LayerRequest;
pub use pull_request_detail::PullRequestDetail;

mod file_search;
mod file_search_actions;
mod focus_drawer;
mod review_walkthrough;
mod search_content_job;
mod viewed_actions;
mod viewed_change;
mod walkthrough_bucket;
mod walkthrough_item;
mod walkthrough_item_id;
mod walkthrough_row;

mod file_search_rendering;
mod focus_drawer_rendering;
mod group_overview_rendering;
mod guided_review_rendering;
mod search_preview;
mod walkthrough_actions;
mod walkthrough_item_rendering;
mod walkthrough_rendering;

mod content_match;
mod file_search_match;
mod search_content_result;
mod search_scope;

mod group_diff;
mod group_diff_actions;
mod head_lines;

mod navigation_file_target;
mod open_drawer;
