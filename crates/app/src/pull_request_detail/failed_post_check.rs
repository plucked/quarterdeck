use gpui::EntityId;

/// The re-read of the conversations after a single comment's post failed
/// unclearly, while it runs: Comment now waits for it, since GitHub may
/// have taken the comment and a retry could post it twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailedPostCheck {
    /// The text area of the editor the failed post came from, when it was
    /// still open; a failed re-read warns there.
    pub editor: Option<EntityId>,
}
