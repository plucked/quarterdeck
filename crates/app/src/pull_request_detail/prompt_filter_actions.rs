use std::path::PathBuf;

use futures::{StreamExt as _, channel::mpsc};
use gpui::{Context, ScrollStrategy, Window};
use qd_studio::{AgentRunError, ClaudeModel, PromptFilterAnswer, ReaderFamiliarity, find_claude};

use super::candidate_file::CandidateFile;
use super::instruction_check::InstructionCheck;
use super::open_drawer::OpenDrawer;
use super::prompt_filter_job::PromptFilterJob;
use super::prompt_filter_snapshot::PromptFilterSnapshot;
use super::prompt_filter_start::PromptFilterStart;
use super::prompt_filter_task::PromptFilterTask;
use super::pull_request_detail::PullRequestDetail;
use super::review_run_id::new_review_run_id;
use super::run_cancel::RunCancel;
use super::studio_request::studio_request;
use crate::text_area::TextAreaEvent;
use crate::ui_state::UiStateRecorder;

/// What the drawer says when the `claude` program cannot be found.
const CLAUDE_NOT_FOUND: &str = "Claude Code was not found. Install it from claude.ai/code and log in once in a terminal, then try again.";

impl PullRequestDetail {
    /// What a prompt filter run started now would be made for: the shown
    /// review scope and its head and base commits; `None` before the files load.
    pub(super) fn prompt_filter_snapshot(&self) -> Option<PromptFilterSnapshot> {
        Some(PromptFilterSnapshot {
            scope: self.review_scope()?.clone(),
            head_sha: self.shown_head_sha.clone(),
            base_sha: self.shown_base_sha.clone(),
        })
    }

    /// Opens the prompt filter drawer in place of the Kind and Type filters,
    /// focusing its field, or closes it.
    pub(super) fn toggle_prompt_filter_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_drawer.open = self.focus_drawer.open.toggled(OpenDrawer::PromptFilter);
        if self.focus_drawer.open == OpenDrawer::PromptFilter {
            self.focus_drawer.prompt_input.read(cx).focus(window);
        }
        cx.notify();
    }

    /// The instruction field: typing re-checks the instruction, ⌘↩ starts
    /// a run, Escape closes the drawer (a run goes on).
    pub(super) fn on_prompt_filter_input(&mut self, event: TextAreaEvent, cx: &mut Context<Self>) {
        match event {
            TextAreaEvent::Changed => {
                self.prompt_filter.instruction =
                    InstructionCheck::of(self.focus_drawer.prompt_input.read(cx).text());
            }
            TextAreaEvent::Submit => self.start_prompt_filter(cx),
            TextAreaEvent::Cancel => self.focus_drawer.open = OpenDrawer::Closed,
            TextAreaEvent::FormattingChanged
            | TextAreaEvent::LayoutChanged
            | TextAreaEvent::SubmitNow => return,
        }
        cx.notify();
    }

    /// Picks the model the next run uses, remembered with the review layout.
    pub(super) fn set_prompt_filter_model(&mut self, model: ClaudeModel, cx: &mut Context<Self>) {
        self.prompt_filter.model = model;
        UiStateRecorder::record_review_layout(cx, self.review_layout());
        cx.notify();
    }

    /// Whether Filter starts a run now, by the instruction, the run state,
    /// the loaded files and how many of them are viewed: the one decision
    /// behind the Filter button, its hint and a click (or ⌘↩). Cheap: it
    /// counts, it does not walk the files.
    pub(super) fn prompt_filter_start_decision(&self) -> PromptFilterStart {
        let loaded = self.loaded_files().len();
        let unviewed = loaded.saturating_sub(self.file_review.viewed_count());
        self.prompt_filter.start_decision(loaded, unviewed)
    }

    /// Starts a run over the shown review's unviewed files when the
    /// instruction, the files and the run state allow it; a refused start
    /// changes nothing (the drawer already shows why).
    pub(super) fn start_prompt_filter(&mut self, cx: &mut Context<Self>) {
        // Decide by the files and marks as they are at the click.
        match self.prompt_filter_start_decision() {
            PromptFilterStart::Start => {}
            PromptFilterStart::AlreadyRunning
            | PromptFilterStart::NoFilesLoaded
            | PromptFilterStart::EmptyInstruction
            | PromptFilterStart::InstructionTooLong
            | PromptFilterStart::EveryFileViewed => return,
        }
        let candidates = CandidateFile::unviewed(self.loaded_files(), |filename| {
            self.file_review.is_viewed(filename)
        });

        // Found at the click, so installing Claude Code needs no restart.
        let Some(program) = find_claude() else {
            self.prompt_filter.error = Some(CLAUDE_NOT_FOUND.into());
            cx.notify();
            return;
        };
        self.run_prompt_filter_with(program, candidates, cx);
    }

    /// Runs `program` as Claude over `candidates` in the background,
    /// following its progress; the answer becomes the result only for the
    /// run and files still shown when it ends.
    pub(super) fn run_prompt_filter_with(
        &mut self,
        program: PathBuf,
        candidates: Vec<CandidateFile>,
        cx: &mut Context<Self>,
    ) {
        let (Some(pull_request), Some(snapshot)) =
            (self.pull_request().cloned(), self.prompt_filter_snapshot())
        else {
            return;
        };

        // The request holds only the candidates, so the run judges nothing else.
        let files: Vec<_> = candidates
            .iter()
            .filter_map(|candidate| self.loaded_files().get(candidate.index).cloned())
            .collect();
        let run_id = new_review_run_id();
        let (cancel, cancel_flag) = RunCancel::new();
        let model = self.prompt_filter.model;
        let job = PromptFilterJob {
            program,
            request: studio_request(
                &pull_request,
                self.target(),
                self.review_layers(),
                &files,
                ReaderFamiliarity::default(),
            ),
            instruction: self
                .focus_drawer
                .prompt_input
                .read(cx)
                .text()
                .trim()
                .to_owned(),
            run_id: run_id.clone(),
            snapshot_id: snapshot.snapshot_id(),
            model,
            cancel: cancel_flag,
        };

        // Run in the background; progress and the outcome come back by run id.
        let task_run_id = run_id.clone();
        let task = cx.spawn(async move |detail, cx| {
            let (sender, mut progress) = mpsc::unbounded();
            let run = cx.background_executor().spawn(async move {
                job.run(&mut |step| {
                    sender.unbounded_send(step).ok();
                })
            });
            while let Some(step) = progress.next().await {
                let shown = detail.update(cx, |detail, cx| {
                    if detail.prompt_filter.record_progress(&task_run_id, step) {
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
            let outcome = run.await;
            detail
                .update(cx, |detail, cx| {
                    detail.finish_prompt_filter(&task_run_id, outcome, cx);
                })
                .ok();
        });
        self.prompt_filter.begin(PromptFilterTask {
            run_id,
            snapshot,
            candidates,
            model,
            _cancel: cancel,
            _task: task,
        });
        cx.notify();
    }

    /// Takes in a run's outcome while the detail shows what it shows now;
    /// a new result starts its list at the top. A failed or cancelled run
    /// keeps the instruction and the open drawer, so the reviewer can retry.
    pub(super) fn finish_prompt_filter(
        &mut self,
        run_id: &str,
        outcome: Result<PromptFilterAnswer, AgentRunError>,
        cx: &mut Context<Self>,
    ) {
        let shown = self.prompt_filter_snapshot();
        if self
            .prompt_filter
            .finish_run(run_id, shown.as_ref(), outcome)
        {
            self.focus_drawer
                .match_scroll
                .scroll_to_item(0, ScrollStrategy::Top);
        }
        self.refresh_prompt_filter_markable();
        cx.notify();
    }

    /// Stops the run in flight and its `claude` process.
    pub(super) fn cancel_prompt_filter(&mut self, cx: &mut Context<Self>) {
        self.prompt_filter.cancel();
        cx.notify();
    }

    /// Clears the result without marking anything, and ends the filter's
    /// interaction like Mark N viewed.
    pub(super) fn dismiss_prompt_filter(&mut self, cx: &mut Context<Self>) {
        self.end_prompt_filter_interaction(cx);
    }

    /// How many matches "Mark N viewed" marks now, as last worked out.
    pub(super) fn prompt_filter_markable(&self) -> usize {
        self.prompt_filter.markable
    }

    /// Works out again how many matches Mark N viewed marks: called where
    /// the result, the viewed marks or the loaded files change, so
    /// rendering reads a number.
    pub(super) fn refresh_prompt_filter_markable(&mut self) {
        self.prompt_filter.markable = self.prompt_filter_files_to_mark().len();
    }

    /// The loaded-file indexes Mark N viewed marks: the result's unviewed
    /// matches still at their judged patch, and none for a result made for
    /// other files than those shown. The one decision behind the button's
    /// count and the marking itself.
    fn prompt_filter_files_to_mark(&self) -> Vec<usize> {
        let shown = self.prompt_filter_snapshot();
        self.prompt_filter
            .result
            .as_ref()
            .filter(|result| Some(&result.snapshot) == shown.as_ref())
            .map_or_else(Vec::new, |result| {
                result.files_to_mark(self.loaded_files(), |filename| {
                    self.file_review.is_viewed(filename)
                })
            })
    }

    /// Marks the result's unviewed, unchanged matches viewed in one bulk
    /// action, so Undo and the GitHub viewed sync treat it like any other,
    /// then ends the filter's interaction; a result with nothing to mark
    /// (made for other files than those shown) changes nothing.
    pub(super) fn apply_prompt_filter(&mut self, cx: &mut Context<Self>) {
        let indexes = self.prompt_filter_files_to_mark();
        if indexes.is_empty() {
            return;
        }
        self.set_files_viewed(&indexes, true, cx);
        self.end_prompt_filter_interaction(cx);
    }

    /// What Mark N viewed and Dismiss both finish with: the result and the
    /// instruction cleared, the drawer closed; the model stays, and the
    /// footer's Undo still covers a marking.
    fn end_prompt_filter_interaction(&mut self, cx: &mut Context<Self>) {
        self.prompt_filter.clear_result();
        self.prompt_filter.instruction = InstructionCheck::Empty;
        self.focus_drawer
            .prompt_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        if self.focus_drawer.open == OpenDrawer::PromptFilter {
            self.focus_drawer.open = OpenDrawer::Closed;
        }
        cx.notify();
    }

    /// Shows the matched file at `position` of the result in the diff,
    /// when it is still loaded with the patch the run judged.
    pub(super) fn show_prompt_filter_match(&mut self, position: usize, cx: &mut Context<Self>) {
        let index = self
            .prompt_filter
            .result
            .as_ref()
            .and_then(|result| result.matches.get(position))
            .and_then(|matched| matched.loaded_index(self.loaded_files()));
        if let Some(index) = index {
            self.show_file_in_diff(index, cx);
        }
    }
}
