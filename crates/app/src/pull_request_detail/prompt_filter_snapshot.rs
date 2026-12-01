use qd_cache::ReviewScope;

/// What a prompt filter run was made for: the review scope and the shown
/// head and base commits when it started. A run's answer and a result
/// count only while the detail still shows exactly this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PromptFilterSnapshot {
    pub scope: ReviewScope,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
}

impl PromptFilterSnapshot {
    /// The snapshot identity bound into the run's receipt: `head:base`,
    /// each empty when unknown.
    pub fn snapshot_id(&self) -> String {
        format!(
            "{}:{}",
            self.head_sha.as_deref().unwrap_or(""),
            self.base_sha.as_deref().unwrap_or("")
        )
    }
}
