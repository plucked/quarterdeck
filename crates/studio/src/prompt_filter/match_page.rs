use super::PromptFilterMatch;

/// One page of the current matches in inventory order; `next_offset`
/// addresses the next match, `None` on the last page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchPage {
    pub matches: Vec<PromptFilterMatch>,
    pub total: usize,
    pub next_offset: Option<usize>,
}
