use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::mcp_model::McpModel;
use crate::mcp_run_format::McpRunFormat;
use crate::new_process_folder::new_process_folder;
use crate::prompt_filter_guide::PROMPT_FILTER_GUIDE;
use crate::prompt_filter_mcp_handler::{PROMPT_FILTER_TOOL_NAMES, PromptFilterMcpHandler};
use crate::run_mcp_review::{completion_receipt, run_mcp_review};
use crate::{
    AgentProgress, AgentRunError, PromptFilterAnswer, PromptFilterRun, ReviewWorkspace,
    WorkspaceDiff,
};

/// The name of a run's diffs folder in the system's temporary folder, before
/// the process id and time.
const FILTER_FOLDER_PREFIX: &str = "quarterdeck-filter-";

/// Runs Claude with the reviewer's chosen model to decide which candidate
/// files satisfy the instruction in `prompt` (from `prompt_filter_prompt`),
/// and returns the matches it finished. Blocks; run it off the UI thread.
///
/// The agent works in a new folder holding only `diffs/<path>.diff` for each
/// candidate with a diff (a path that would leave the folder is skipped),
/// with Read, Grep, Glob and Agent; the folder is removed when the run ends,
/// whether it succeeded, failed or was cancelled. A successful terminal
/// event, exit 0 and the exact receipt `filter_finish` issued are required.
pub fn run_prompt_filter(
    program: &Path,
    prompt: &str,
    run: PromptFilterRun<'_>,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(AgentProgress),
) -> Result<PromptFilterAnswer, AgentRunError> {
    // A folder of diffs only, removed when `folder` is dropped on every path out.
    let folder = ReviewWorkspace::owning(
        new_process_folder(&std::env::temp_dir(), FILTER_FOLDER_PREFIX)
            .map_err(AgentRunError::Start)?,
    );
    write_candidate_diffs(folder.path(), run);

    // The endpoint and this function both own the draft while the run lasts.
    let paths = run
        .candidates
        .iter()
        .map(|candidate| candidate.path.clone())
        .collect();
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

/// Writes each candidate's numbered diff to `diffs/<path>.diff`. A file that
/// cannot be written (a name the file system refuses) is left out, like a
/// path leaving the folder: the agent then judges it by its path alone,
/// which the guide keeps conservative.
fn write_candidate_diffs(folder: &Path, run: PromptFilterRun<'_>) {
    for candidate in run.candidates {
        let Some(diff) = &candidate.diff else {
            continue;
        };
        let written = WorkspaceDiff {
            path: candidate.path.clone(),
            listing: diff.clone(),
        };
        let _ = WorkspaceDiff::write_all(folder, std::slice::from_ref(&written));
    }
}
