use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::mcp_model::McpModel;
use crate::mcp_run_format::McpRunFormat;
use crate::new_process_folder::new_process_folder;
use crate::prompt_filter_guide::PROMPT_FILTER_GUIDE;
use crate::prompt_filter_mcp_handler::{PROMPT_FILTER_TOOL_NAMES, PromptFilterMcpHandler};
use crate::run_mcp_review::{completion_receipt, run_mcp_review};
use crate::write_prompt_filter_diffs::write_prompt_filter_diffs;
use crate::{
    AgentProgress, AgentRunError, CandidateDiff, PromptFilterAnswer, PromptFilterRun,
    ReviewWorkspace,
};

/// The name of a run's diffs folder in `filter_folder_parent`, before the
/// process id and time.
pub(crate) const FILTER_FOLDER_PREFIX: &str = "quarterdeck-filter-";

/// Runs Claude with the reviewer's chosen model to decide which candidate
/// files satisfy the instruction in `prompt` (from `prompt_filter_prompt`),
/// and returns the matches it finished. Blocks; run it off the UI thread.
///
/// The agent works in a new folder holding only `diffs/<path>.diff` for each
/// candidate with `CandidateDiff::File`, each starting with a `path:` line,
/// with Read, Grep, Glob and Agent; the folder is removed when the run ends,
/// whether it succeeded, failed or was cancelled (one left by a crash goes
/// at the next launch: `clean_orphan_filter_folders`). The agent can match
/// only candidates it can judge by their own diff or path: not an
/// unmatchable one, nor one whose diff file was left out (a path leaving
/// the folder, a name the file system refuses or takes for another
/// candidate's). A successful terminal event, exit 0 and the exact receipt
/// `filter_finish` issued are required.
pub fn run_prompt_filter(
    program: &Path,
    prompt: &str,
    run: PromptFilterRun<'_>,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(AgentProgress),
) -> Result<PromptFilterAnswer, AgentRunError> {
    // A folder of diffs only, removed when `folder` is dropped on every path out.
    let folder = ReviewWorkspace::owning(
        new_process_folder(&filter_folder_parent(), FILTER_FOLDER_PREFIX)
            .map_err(AgentRunError::Start)?,
    );
    let written = write_prompt_filter_diffs(folder.path(), run.candidates);

    // Only the candidates the agent can judge by their own diff or path are matchable.
    let paths = run
        .candidates
        .iter()
        .filter(|candidate| match &candidate.diff {
            CandidateDiff::File(_) => written.contains(candidate.path.as_str()),
            CandidateDiff::NoFile => true,
            CandidateDiff::Unmatchable => false,
        })
        .map(|candidate| candidate.path.clone())
        .collect();

    // The endpoint and this function both own the draft while the run lasts.
    let handler = Arc::new(PromptFilterMcpHandler::new(
        run.run_id,
        run.snapshot_id,
        paths,
    ));
    let answer = run_mcp_review(
        program,
        prompt,
        Some(folder.path()),
        McpRunFormat {
            guide: PROMPT_FILTER_GUIDE,
            tool_names: PROMPT_FILTER_TOOL_NAMES,
            model: McpModel::Chosen(run.model),
        },
        &handler,
        cancel,
        on_progress,
    )?;

    // The matches come from the sealed draft, never from the model's answer.
    let receipt = completion_receipt(&answer)?.to_owned();
    let matches = handler
        .finished_matches(&receipt)
        .map_err(AgentRunError::Failed)?;
    Ok(PromptFilterAnswer {
        matches,
        answer,
        validation_receipt: receipt,
    })
}

/// Where runs make their folders: the system's temporary folder, per user
/// on macOS (`$TMPDIR`).
pub(crate) fn filter_folder_parent() -> PathBuf {
    std::env::temp_dir()
}
