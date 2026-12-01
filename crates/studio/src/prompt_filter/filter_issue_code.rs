/// Why a mark or unmark call was rejected, as the agent reads it to repair the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterIssueCode {
    /// The path is not one of the run's candidate files.
    UnknownPath,
    /// The same path appears twice in one call.
    DuplicatePath,
    /// The reason is empty or only whitespace.
    EmptyReason,
    /// The reason is longer than `MAX_REASON_CHARS`.
    ReasonTooLong,
    /// The call carries no entries.
    EmptyBatch,
    /// The call carries more than `MAX_FILTER_BATCH` entries.
    TooManyEntries,
    /// The filter was finished; its matches no longer change.
    AlreadyFinished,
}

impl FilterIssueCode {
    /// The protocol spelling, independent of Rust's variant naming.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownPath => "unknown_path",
            Self::DuplicatePath => "duplicate_path",
            Self::EmptyReason => "empty_reason",
            Self::ReasonTooLong => "reason_too_long",
            Self::EmptyBatch => "empty_batch",
            Self::TooManyEntries => "too_many_entries",
            Self::AlreadyFinished => "already_finished",
        }
    }
}
