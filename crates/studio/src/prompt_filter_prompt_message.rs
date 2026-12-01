use crate::PromptFilterCandidate;

/// The user message of a prompt filter run, and every candidate file with
/// its numbered diff, in the request's order: what `PromptFilterRun` takes,
/// so the prompt and the run's `diffs/` files show the same listing.
#[derive(Debug, Clone)]
pub struct PromptFilterPrompt {
    pub text: String,
    pub candidates: Vec<PromptFilterCandidate>,
}
