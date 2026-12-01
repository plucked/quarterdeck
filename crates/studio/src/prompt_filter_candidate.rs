use crate::CandidateDiff;

/// One changed file a prompt filter run judges: its exact repository path
/// and what the run does with its diff (`CandidateDiff`: write it to
/// `diffs/<path>.diff`, write nothing, or keep the file from being matched).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptFilterCandidate {
    pub path: String,
    pub diff: CandidateDiff,
}
