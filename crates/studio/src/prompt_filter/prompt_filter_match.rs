/// A file the agent matched to the reviewer's instruction, with its one-line
/// reason written for the reviewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptFilterMatch {
    pub path: String,
    pub reason: String,
}
