use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::Context;
use qd_cache::{ReviewScope, ViewedFile};
use qd_diff::DiffOptions;
use qd_file_tree::FileTree;
use qd_github::{GitHubClient, PullRequest};

use super::brief_key::BriefKey;
use super::changed_files::ChangedFiles;
use super::commit_check::CommitCheck;
use super::context_loads::ContextLoads;
use super::diff_find_end::DiffFindEnd;
use super::fetch_changed_files::{FileSnapshot, fetch_changed_files};
use super::fetch_combined_files::fetch_combined_files;
use super::file_review_state::FileReviewState;
use super::load_progress::LoadProgress;
use super::loaded_file::LoadedFile;
use super::pull_request_detail::PullRequestDetail;
use super::review_target::ReviewTarget;
use super::scroll_anchor::ScrollAnchor;
use super::side_panel_tab::SidePanelTab;
use crate::brief_view::PreparedBrief;
use crate::shared_cache::SharedCache;
use crate::ui_state::{
    SharedUiStateStore, UiStateRecorder, read_brief, read_review_notes, read_viewed_files,
};

/// A download is reported again only after this many more bytes, so the
/// pane redraws a few times a second rather than for every chunk.
const DOWNLOAD_REPORT_BYTES: u64 = 256 * 1024;

/// A pull request's changed files as loaded on the background executor,
/// with the viewed marks saved for it.
struct FetchedChanges {
    /// In tree order: `tree`'s file indexes are positions here.
    files: Vec<LoadedFile>,
    tree: FileTree,
    viewed_marks: Vec<ViewedFile>,
    /// Whose marks those are, for marks set from now on.
    scope: ReviewScope,
    /// The user's review notes of that scope, and the GitHub review's summary.
    notes: Vec<qd_cache::ReviewNote>,
    summary: Option<qd_cache::ReviewSummary>,
    /// The brief stored for that scope, prepared for drawing.
    brief: Option<PreparedBrief>,
    /// The head commit the shown files are of, when known.
    head_sha: Option<String>,
    base_sha: Option<String>,
    smart_filter: Option<qd_studio::SmartFilter>,
}

impl PullRequestDetail {
    /// Loads the files of the review target: the pull request's (from the
    /// cache when current, otherwise from GitHub) or a combined range's (from
    /// the cache, or one diff download), caching what GitHub sent. Shows the
    /// progress while it runs; a combined review still waiting for the stack
    /// only shows that.
    pub(super) fn load_changed_files(&mut self, cx: &mut Context<Self>) {
        let Some(pull_request) = self.pull_request.clone() else {
            return;
        };
        let target = self.target.clone();
        let scope = target.viewed_scope(&pull_request);
        // A brief this session already holds there wins; the stored one is not read.
        let brief_key = BriefKey {
            pull_request_id: pull_request.id,
            target: target.clone(),
        };
        let request = ChangesRequest {
            client: self.services.github.clone(),
            cache: self.services.cache.clone(),
            ui_state: cx.global::<UiStateRecorder>().shared_store(),
            pull_request,
            target: target.clone(),
            scope,
            options: self.diff_settings.diff_options(),
            wants_stored_brief: self.brief().state_of(&brief_key).is_none(),
        };

        // Clear what was shown; a combined review without its layers only waits.
        let first_step = match target {
            ReviewTarget::AwaitingStack => LoadProgress::LoadingStack,
            ReviewTarget::Layer | ReviewTarget::Combined(_) => LoadProgress::ReadingCache,
        };
        self.changed_files = Some(ChangedFiles::Loading(first_step));
        self.file_review = FileReviewState::default();
        self.viewed_undo.clear();
        self.walkthrough = super::review_walkthrough::ReviewWalkthrough::default();
        self.end_diff_find(DiffFindEnd::ReviewChanged);
        self.focus_drawer.reset_contents();
        // A run or result for the files shown before no longer fits; the instruction stays.
        self.prompt_filter.clear_for_new_files();
        self.file_tree.search = super::file_search::FileSearch::default();
        self.focus_drawer
            .input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.viewed_scope = None;
        // The head is known again with the files; until then no brief is compared with it.
        self.shown_head_sha = None;
        self.shown_base_sha = None;
        self.reset_review();
        self.syntax_task = None;
        self.context_loads = ContextLoads::default();
        self.highlight_progress = None;
        self.rebuild_rows(ScrollAnchor::Top);
        cx.notify();
        if target == ReviewTarget::AwaitingStack {
            self.files_task = None;
            return;
        }

        self.files_task = Some(cx.spawn(async move |detail, cx| {
            // Load on the background executor, reporting progress through a channel.
            let (progress_sender, mut progress) = mpsc::unbounded();
            let load = cx.background_executor().spawn(async move {
                let report = |step| {
                    progress_sender.unbounded_send(step).ok();
                };
                fetch_changes(request, &report)
            });

            // Show each step as it is reported; the channel ends with the load.
            while let Some(step) = progress.next().await {
                let shown = detail.update(cx, |detail, cx| {
                    if let Some(ChangedFiles::Loading(current)) = detail.changed_files.as_mut() {
                        *current = step;
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
            let loaded = load.await;

            // Show the files at the pending position, then color them; a closed view drops it.
            detail
                .update(cx, |detail, cx| {
                    detail.changed_files = Some(match loaded {
                        Ok(fetched) => detail.take_fetched_changes(fetched, cx),
                        Err(error) => ChangedFiles::Failed(format!("{error:#}").into()),
                    });
                    detail.refresh_prompt_filter_markable();
                    detail.rebuild_rows(ScrollAnchor::Top);
                    detail.resume_guided_review(cx);
                    detail.highlight_syntax(cx);
                    detail.load_github_review(cx);
                    // A refresh's re-check that waited for these files asks now.
                    detail.run_waiting_recheck(cx);
                    cx.notify();
                })
                .ok();
        }));
    }

    /// Takes in what a load fetched: the viewed marks, the review notes and
    /// summary, the head commit, the stored brief and the file tree; returns
    /// the loaded files.
    fn take_fetched_changes(
        &mut self,
        fetched: FetchedChanges,
        cx: &mut Context<Self>,
    ) -> ChangedFiles {
        self.invalidate_guided_review(
            &fetched.scope,
            fetched.head_sha.as_deref(),
            fetched.base_sha.as_deref(),
        );
        self.brief_mut().invalidate_runs(
            &fetched.scope,
            fetched.head_sha.as_deref(),
            fetched.base_sha.as_deref(),
        );
        self.file_review = FileReviewState::for_loaded(
            &fetched.files,
            &fetched.viewed_marks,
            self.diff_settings.large_diffs,
        );
        self.emit_viewed_progress(&fetched.scope, &fetched.files, cx);
        self.viewed_scope = Some(fetched.scope);
        self.review.comments.notes = fetched.notes;
        // Single comments kept as drafts while this scope loaded show now.
        self.merge_held_drafts();
        self.review.comments.summary = fetched.summary.unwrap_or_default();
        self.review.comments.head_sha.clone_from(&fetched.head_sha);
        self.review.comments.base_sha.clone_from(&fetched.base_sha);
        self.shown_head_sha = fetched.head_sha;
        self.shown_base_sha = fetched.base_sha;
        if let Some(brief) = fetched.brief {
            self.show_stored_brief(brief);
        }
        // A summary editor opened while loading holds no saved summary; it
        // is made again with the loaded one, so typing never overwrites it.
        self.review.drop_summary_editor();
        if self.review.tab == SidePanelTab::Review {
            self.show_side_panel_tab(SidePanelTab::Review, cx);
        }
        self.file_tree.reset_for(fetched.tree);
        self.restore_smart_filter(fetched.smart_filter);
        ChangedFiles::Loaded(fetched.files)
    }
}

/// Fetches the files of `target` for `pull_request`, reporting each step;
/// downloads are reported in steps of [`DOWNLOAD_REPORT_BYTES`].
///
/// Blocking: runs on the background executor.
fn fetch_target_files(
    client: Result<GitHubClient, String>,
    cache: &SharedCache,
    pull_request: &PullRequest,
    target: &ReviewTarget,
    report: &dyn Fn(LoadProgress),
) -> anyhow::Result<FileSnapshot> {
    match target {
        ReviewTarget::Layer | ReviewTarget::AwaitingStack => fetch_changed_files(
            client,
            cache,
            pull_request,
            CommitCheck::WhenUpdated,
            &mut |step| report(step),
        ),
        ReviewTarget::Combined(range) => {
            let mut reported_bytes = 0;
            fetch_combined_files(client, cache, range, &mut |download| {
                let is_done = download.total_bytes == Some(download.received_bytes);
                if is_done || download.received_bytes >= reported_bytes + DOWNLOAD_REPORT_BYTES {
                    reported_bytes = download.received_bytes;
                    report(LoadProgress::DownloadingDiff(download));
                }
            })
            .map(|files| FileSnapshot {
                files,
                revision: qd_github::PullRequestRevision {
                    head_sha: range.head_sha.clone(),
                    base_sha: range.base_sha.clone(),
                },
            })
        }
    }
}

/// What a load of the shown files needs on the background executor.
struct ChangesRequest {
    client: Result<GitHubClient, String>,
    cache: SharedCache,
    ui_state: SharedUiStateStore,
    pull_request: PullRequest,
    target: ReviewTarget,
    /// Whose marks, notes and brief to read.
    scope: ReviewScope,
    options: DiffOptions,
    /// Whether to read the stored brief: not when this session holds one there.
    wants_stored_brief: bool,
}

/// Fetches the files `request` asks for and builds their diffs in tree
/// order, with the viewed marks, notes, summary, stored brief and head
/// commit of its scope, reporting each step.
///
/// Blocking: runs on the background executor.
fn fetch_changes(
    request: ChangesRequest,
    report: &dyn Fn(LoadProgress),
) -> anyhow::Result<FetchedChanges> {
    let ChangesRequest {
        client,
        cache,
        ui_state,
        pull_request,
        target,
        scope,
        options,
        wants_stored_brief,
    } = request;
    let FileSnapshot { files, revision } =
        fetch_target_files(client, &cache, &pull_request, &target, report)?;

    // Build every diff here too: word comparisons can take a moment on big files.
    report(LoadProgress::BuildingDiffs { files: files.len() });
    let built: Vec<LoadedFile> = files
        .into_iter()
        .map(|file| LoadedFile::at_revision(file, options, Some(&revision)))
        .collect();

    // Put the files in tree order, so the tree and the diff agree.
    let paths: Vec<&str> = built.iter().map(LoadedFile::filename).collect();
    let ordered: Vec<LoadedFile> = FileTree::build(&paths)
        .file_order()
        .into_iter()
        .map(|index| built[index].clone())
        .collect();
    let ordered_paths: Vec<&str> = ordered.iter().map(LoadedFile::filename).collect();
    let tree = FileTree::build(&ordered_paths);
    let notes_and_summary = read_review_notes(&ui_state, &scope);

    // The stored brief of this scope, and the head the files are of.
    let brief = wants_stored_brief
        .then(|| read_prepared_brief(&ui_state, &scope))
        .flatten();
    let head_sha = Some(revision.head_sha);
    let base_sha = Some(revision.base_sha);
    let smart_filter = ui_state
        .lock()
        .smart_filter(&scope)
        .unwrap_or_else(|error| {
            eprintln!("ui state: ignoring a stored smart filter: {error:#}");
            None
        });
    Ok(FetchedChanges {
        files: ordered,
        tree,
        viewed_marks: read_viewed_files(&ui_state, &scope),
        notes: notes_and_summary.0,
        summary: notes_and_summary.1,
        scope,
        brief,
        head_sha,
        base_sha,
        smart_filter,
    })
}

/// The brief stored for `scope`, prepared for drawing (Markdown parsed,
/// diagrams laid out); `None` without one. Blocks: background executor.
fn read_prepared_brief(store: &SharedUiStateStore, scope: &ReviewScope) -> Option<PreparedBrief> {
    read_brief(store, scope).map(|stored| PreparedBrief::prepare(stored.studio, stored.record))
}
