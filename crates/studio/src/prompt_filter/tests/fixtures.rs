use crate::prompt_filter::{PromptFilterDraft, PromptFilterMatch};

/// A draft of run `run` and snapshot `snapshot` over `paths`.
pub(super) fn draft(paths: &[&str]) -> PromptFilterDraft {
    PromptFilterDraft::new(
        "run".into(),
        "snapshot".into(),
        paths.iter().map(|path| (*path).to_owned()).collect(),
    )
}

/// A match of `path` with `reason`.
pub(super) fn entry(path: &str, reason: &str) -> PromptFilterMatch {
    PromptFilterMatch {
        path: path.into(),
        reason: reason.into(),
    }
}

/// The paths as owned strings, for unmark calls.
pub(super) fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}
