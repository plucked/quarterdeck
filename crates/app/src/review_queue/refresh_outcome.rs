/// How a queue refresh ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The lists came in.
    Succeeded,
    /// A request failed and the lists kept what they had.
    Failed,
}
