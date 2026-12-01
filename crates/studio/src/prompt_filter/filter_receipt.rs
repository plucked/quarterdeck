/// The opaque proof that a filter was finished: `prompt-filter-v1:<sha256 hex>`
/// over the contract version, run, snapshot, every candidate path and the
/// matches with their reasons in inventory order. Issued only by the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterReceipt(String);

impl FilterReceipt {
    pub(crate) fn new(contract_version: &str, digest: &str) -> Self {
        Self(format!("{contract_version}:{digest}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
