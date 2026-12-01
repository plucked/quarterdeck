use crate::{ClaudeModel, PromptFilterCandidate};

/// What one prompt filter run is about: the app's run and snapshot
/// identities (bound into the receipt), the candidate files with their
/// numbered diffs (from `PromptFilterPrompt::candidates`), and the model the
/// reviewer picked.
#[derive(Debug, Clone, Copy)]
pub struct PromptFilterRun<'a> {
    pub run_id: &'a str,
    pub snapshot_id: &'a str,
    pub candidates: &'a [PromptFilterCandidate],
    pub model: ClaudeModel,
}
