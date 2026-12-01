use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use qd_studio::{
    AgentProgress, AgentRunError, ClaudeModel, PromptFilterAnswer, PromptFilterRun, StudioRequest,
    prompt_filter_prompt, run_prompt_filter,
};

/// Everything a prompt filter run needs, pinned at the click: the `claude`
/// program, the request built from the candidate files only, the
/// reviewer's instruction, the run's identities and model, and the flag its
/// `RunCancel` sets. The program is a field so a test can hand in a fake.
pub(super) struct PromptFilterJob {
    pub program: PathBuf,
    pub request: StudioRequest,
    pub instruction: String,
    pub run_id: String,
    pub snapshot_id: String,
    pub model: ClaudeModel,
    pub cancel: Arc<AtomicBool>,
}

impl PromptFilterJob {
    /// Builds the prompt and runs Claude over the candidates, reporting
    /// progress. Blocking: runs on the background executor. The run makes
    /// and removes its own folder of diffs.
    pub fn run(
        self,
        report: &mut dyn FnMut(AgentProgress),
    ) -> Result<PromptFilterAnswer, AgentRunError> {
        // The prompt lists every candidate's numbered diff, so it is built here, off the UI thread.
        let prompt = prompt_filter_prompt(&self.request, &self.instruction);
        run_prompt_filter(
            &self.program,
            &prompt.text,
            PromptFilterRun {
                run_id: &self.run_id,
                snapshot_id: &self.snapshot_id,
                candidates: &prompt.candidates,
                model: self.model,
            },
            &self.cancel,
            report,
        )
    }
}
