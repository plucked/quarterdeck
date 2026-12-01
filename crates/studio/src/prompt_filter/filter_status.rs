/// The outcome of a prompt filter draft operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterStatus {
    /// The call was applied whole.
    Accepted,
    /// The call was refused whole; nothing changed.
    Rejected,
    /// The filter is sealed and its receipt issued.
    Finished,
}

impl FilterStatus {
    /// The protocol spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Finished => "finished",
        }
    }
}
