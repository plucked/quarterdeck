/// What a prompt filter run does with one candidate file's diff, decided
/// by `prompt_filter_prompt` so the prompt and the run's folder agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateDiff {
    /// The numbered diff (the `base head mark text` listing the prompt
    /// shows), written to `diffs/<path>.diff` under a `path:` header line.
    File(String),
    /// No diff file: the file has no diff (binary, generated, too large),
    /// so only its path and status judge it, or the prompt lists its diff
    /// and its path collides with another candidate's on a case-insensitive
    /// file system, where a file of its own could hold the other's diff.
    NoFile,
    /// The agent may not match the file: its path collides and its diff did
    /// not fit in the prompt, or its path holds control characters, which
    /// the prompt can only show escaped. The run leaves it out of the
    /// inventory, so `filter_mark` refuses it.
    Unmatchable,
}
