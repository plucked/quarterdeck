use gpui::Task;
use qd_studio::ClaudeModel;

use super::candidate_file::CandidateFile;
use super::prompt_filter_snapshot::PromptFilterSnapshot;
use super::run_cancel::RunCancel;

/// A prompt filter run in flight: its id (a late answer of an older run is
/// told apart by it), what it was started for, the files it judges and the
/// model it runs. Dropping it drops the task and its `RunCancel`, which
/// stops the `claude` process.
pub(super) struct PromptFilterTask {
    pub run_id: String,
    pub snapshot: PromptFilterSnapshot,
    pub candidates: Vec<CandidateFile>,
    pub model: ClaudeModel,
    pub _cancel: RunCancel,
    pub _task: Task<()>,
}
