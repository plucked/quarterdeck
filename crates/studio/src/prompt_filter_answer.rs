use crate::AgentAnswer;
use crate::prompt_filter::PromptFilterMatch;

/// A finished prompt filter: the matched files with their reasons in
/// inventory order (possibly none), the run's answer (cost, session, model,
/// transcript) and the receipt the completion echoed.
#[derive(Debug, Clone)]
pub struct PromptFilterAnswer {
    pub matches: Vec<PromptFilterMatch>,
    pub answer: AgentAnswer,
    pub validation_receipt: String,
}
