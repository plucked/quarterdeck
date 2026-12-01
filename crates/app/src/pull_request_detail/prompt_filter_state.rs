use qd_studio::{AgentProgress, AgentRunError, ClaudeModel, PromptFilterAnswer};

use super::instruction_check::InstructionCheck;
use super::prompt_filter_result::PromptFilterResult;
use super::prompt_filter_snapshot::PromptFilterSnapshot;
use super::prompt_filter_start::{PromptFilterStart, PromptFilterStartFacts};
use super::prompt_filter_task::PromptFilterTask;

/// The prompt filter of one detail pane, for the session: the check of the
/// instruction typed (its text lives in the drawer's field), the model
/// picked (restored at launch), the run in flight with its progress, the
/// last failure, the result waiting for the reviewer, and how many of its
/// files Mark N viewed marks now (`markable`, worked out by the detail
/// whenever the result, the viewed marks or the loaded files change, so
/// rendering reads a number). A new load of the files clears the run and
/// the result but keeps the instruction and the model.
#[derive(Default)]
pub(super) struct PromptFilterState {
    pub instruction: InstructionCheck,
    pub model: ClaudeModel,
    pub run: Option<PromptFilterTask>,
    pub progress: Option<AgentProgress>,
    pub error: Option<String>,
    pub result: Option<PromptFilterResult>,
    pub markable: usize,
}

impl PromptFilterState {
    /// Nothing run yet, with the `model` restored from the review layout.
    pub fn new(model: ClaudeModel) -> Self {
        Self {
            model,
            ..Self::default()
        }
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// Whether a result waits for the reviewer: Mark N viewed and Dismiss both clear it.
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }

    /// Whether a click on Filter starts a run, with `loaded_files` loaded
    /// and `candidates` of them unviewed.
    pub fn start_decision(&self, loaded_files: usize, candidates: usize) -> PromptFilterStart {
        PromptFilterStart::decide(PromptFilterStartFacts {
            is_running: self.is_running(),
            loaded_files,
            instruction: self.instruction,
            candidates,
        })
    }

    /// Takes in a started run: it replaces the previous result and error.
    pub fn begin(&mut self, run: PromptFilterTask) {
        self.run = Some(run);
        self.progress = None;
        self.error = None;
        self.clear_result();
    }

    /// Records `progress` of the run `run_id`; `false` when another run (or
    /// none) is current, so a stale report changes nothing.
    pub fn record_progress(&mut self, run_id: &str, progress: AgentProgress) -> bool {
        if self.run.as_ref().is_none_or(|run| run.run_id != run_id) {
            return false;
        }
        self.progress = Some(progress);
        true
    }

    /// Takes in the outcome of run `run_id` while the detail shows `shown`;
    /// `false` when it is dropped. Only the current run's outcome counts,
    /// and only while the scope and the head and base commits are still the
    /// ones it started with: a run over other files ends without a result.
    /// A cancelled run shows nothing; a failure shows its reason.
    pub fn finish_run(
        &mut self,
        run_id: &str,
        shown: Option<&PromptFilterSnapshot>,
        outcome: Result<PromptFilterAnswer, AgentRunError>,
    ) -> bool {
        // Only the current run's answer counts, for what it started with.
        let Some(run) = self.run.take_if(|run| run.run_id == run_id) else {
            return false;
        };
        self.progress = None;
        if Some(&run.snapshot) != shown {
            return false;
        }
        match outcome {
            Ok(answer) => {
                self.error = None;
                self.result = Some(PromptFilterResult::new(
                    run.snapshot,
                    &run.candidates,
                    answer.matches,
                    run.model,
                    answer.answer.cost_usd,
                ));
            }
            Err(AgentRunError::Cancelled) => self.error = None,
            Err(
                error @ (AgentRunError::Start(_)
                | AgentRunError::Failed(_)
                | AgentRunError::NoAnswer),
            ) => self.error = Some(format!("The filter run failed: {error}")),
        }
        true
    }

    /// Stops the run in flight (its `claude` process too); a cancelled run shows nothing.
    pub fn cancel(&mut self) {
        self.run = None;
        self.progress = None;
        self.error = None;
    }

    /// Drops the result (marked, dismissed or no longer fitting the files) and its count.
    pub fn clear_result(&mut self) {
        self.result = None;
        self.markable = 0;
    }

    /// Forgets the run and the result made for files no longer shown (a
    /// new load, nothing shown, another revision), stopping the run; the
    /// instruction and the model stay.
    pub fn clear_for_new_files(&mut self) {
        self.run = None;
        self.progress = None;
        self.error = None;
        self.clear_result();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use gpui::Task;
    use qd_cache::{PatchFingerprint, ReviewScope};
    use qd_github::PullRequestFile;
    use qd_studio::{AgentAnswer, PromptFilterMatch};

    use super::*;
    use crate::pull_request_detail::candidate_file::CandidateFile;
    use crate::pull_request_detail::run_cancel::RunCancel;

    /// What every run here was started for.
    fn snapshot() -> PromptFilterSnapshot {
        PromptFilterSnapshot {
            scope: ReviewScope::PullRequest(1),
            head_sha: Some("head".into()),
            base_sha: Some("base".into()),
        }
    }

    /// A run `run_id` over one candidate, `a.rs`, and the flag its cancel guard sets.
    fn run(
        run_id: &str,
    ) -> (
        PromptFilterTask,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        let (cancel, flag) = RunCancel::new();
        let task = PromptFilterTask {
            run_id: run_id.into(),
            snapshot: snapshot(),
            candidates: vec![CandidateFile {
                index: 0,
                filename: "a.rs".into(),
                fingerprint: PatchFingerprint::of(&PullRequestFile {
                    filename: "a.rs".into(),
                    previous_filename: None,
                    status: "modified".into(),
                    additions: 1,
                    deletions: 0,
                    patch: Some("@@ -0,0 +1 @@\n+a\n".into()),
                    sha: None,
                }),
            }],
            model: ClaudeModel::Haiku,
            _cancel: cancel,
            _task: Task::ready(()),
        };
        (task, flag)
    }

    /// A finished run matching `a.rs`.
    fn answer() -> PromptFilterAnswer {
        PromptFilterAnswer {
            matches: vec![PromptFilterMatch {
                path: "a.rs".into(),
                reason: "Only renames a local.".into(),
            }],
            answer: AgentAnswer {
                output: serde_json::Value::Null,
                cost_usd: Some(0.5),
                session_id: None,
                model: None,
                transcript: Vec::new(),
            },
            validation_receipt: "prompt-filter-v1:receipt".into(),
        }
    }

    /// The state with run `run_id` in flight.
    fn running(run_id: &str) -> PromptFilterState {
        let mut state = PromptFilterState::new(ClaudeModel::Haiku);
        state.begin(run(run_id).0);
        state
    }

    /// The current run's answer for the same snapshot becomes the result, with its model and cost.
    #[test]
    fn the_current_run_leaves_its_result() {
        let mut state = running("run-1");
        assert!(state.record_progress(
            "run-1",
            AgentProgress::Filtering {
                matched: 1,
                total_files: 1
            }
        ));
        assert!(state.finish_run("run-1", Some(&snapshot()), Ok(answer())));
        let result = state.result.as_ref().unwrap();
        assert_eq!(result.matches[0].filename, "a.rs");
        assert_eq!(result.model, ClaudeModel::Haiku);
        assert_eq!(result.cost_usd, Some(0.5));
        assert!(state.run.is_none());
        assert!(state.progress.is_none());
    }

    /// Another run's progress and answer change nothing.
    #[test]
    fn a_stale_run_id_is_dropped() {
        let mut state = running("run-2");
        assert!(!state.record_progress("run-1", AgentProgress::Thinking));
        assert!(!state.finish_run("run-1", Some(&snapshot()), Ok(answer())));
        assert_eq!(state.run.as_ref().unwrap().run_id, "run-2");
        assert!(state.progress.is_none());
        assert!(state.result.is_none());
    }

    /// An answer for another head, base or scope than the one shown now leaves no result.
    #[test]
    fn a_changed_snapshot_drops_the_answer() {
        let changes = [
            PromptFilterSnapshot {
                head_sha: Some("new-head".into()),
                ..snapshot()
            },
            PromptFilterSnapshot {
                base_sha: Some("new-base".into()),
                ..snapshot()
            },
            PromptFilterSnapshot {
                scope: ReviewScope::PullRequest(2),
                ..snapshot()
            },
        ];
        for shown in changes {
            let mut state = running("run-1");
            assert!(!state.finish_run("run-1", Some(&shown), Ok(answer())));
            assert!(state.result.is_none());
            assert!(state.run.is_none());
        }
        let mut state = running("run-1");
        assert!(!state.finish_run("run-1", None, Ok(answer())));
        assert!(state.result.is_none());
    }

    /// A failure shows its reason; a cancelled run shows nothing; both keep the instruction for a retry.
    #[test]
    fn failures_say_why_and_cancels_say_nothing() {
        let mut state = running("run-1");
        state.instruction = InstructionCheck::Fits;
        assert!(state.finish_run(
            "run-1",
            Some(&snapshot()),
            Err(AgentRunError::Failed("exit 1".into()))
        ));
        assert_eq!(
            state.error.as_deref(),
            Some("The filter run failed: the agent stopped: exit 1")
        );
        state.begin(run("run-2").0);
        assert!(state.error.is_none());
        assert!(state.finish_run("run-2", Some(&snapshot()), Err(AgentRunError::Cancelled)));
        assert!(state.error.is_none());
        assert_eq!(state.instruction, InstructionCheck::Fits);
        assert_eq!(state.start_decision(2, 1), PromptFilterStart::Start);
    }

    /// A new load stops the run and clears the result, keeping the instruction and the model.
    #[test]
    fn new_files_clear_the_run_and_result_but_keep_the_choices() {
        // A result waits, and a second run is in flight.
        let mut state = running("run-1");
        state.instruction = InstructionCheck::Fits;
        assert!(state.finish_run("run-1", Some(&snapshot()), Ok(answer())));
        let (second, flag) = run("run-2");
        state.run = Some(second);

        // The files load again.
        state.clear_for_new_files();

        // The process is told to stop; the choices stay.
        assert!(flag.load(Ordering::Relaxed));
        assert!(state.run.is_none());
        assert!(state.result.is_none());
        assert_eq!(state.instruction, InstructionCheck::Fits);
        assert_eq!(state.model, ClaudeModel::Haiku);
        assert!(!state.finish_run("run-2", Some(&snapshot()), Ok(answer())));
    }

    /// A new run replaces the last result, and a run in flight blocks a second start.
    #[test]
    fn a_new_run_replaces_the_result_and_blocks_another() {
        let mut state = running("run-1");
        state.instruction = InstructionCheck::Fits;
        assert_eq!(
            state.start_decision(2, 1),
            PromptFilterStart::AlreadyRunning
        );
        assert!(state.finish_run("run-1", Some(&snapshot()), Ok(answer())));
        assert_eq!(state.start_decision(2, 1), PromptFilterStart::Start);
        state.begin(run("run-2").0);
        assert!(state.result.is_none());
    }
}
