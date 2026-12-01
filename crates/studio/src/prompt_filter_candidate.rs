/// One changed file a prompt filter run judges: its exact repository path
/// and, when the app had one, its numbered diff (the `base head mark text`
/// listing the prompt shows). `run_prompt_filter` writes each diff to
/// `diffs/<path>.diff` in the run's folder. A file without a diff (binary,
/// generated, too large) can only be judged by its path and status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptFilterCandidate {
    pub path: String,
    pub diff: Option<String>,
}
