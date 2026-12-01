use std::time::Duration;

/// When the next send may start, after one finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextSend {
    /// Right away (when anything is left).
    Now,
    /// After GitHub's throttling wait.
    After(Duration),
}
