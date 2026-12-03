/// Which of the user's own lists a recorded finish changed, so each is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinishedCopies {
    /// The Opened list holds the pull request.
    pub is_opened_changed: bool,
    /// The Pinned list holds it.
    pub is_pinned_changed: bool,
}
