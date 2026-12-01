use gpui::SharedString;

/// What became of the open editor's Comment now / Reply now, shown where
/// its hint is until the next keystroke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostOutcome {
    /// It was not posted, or the answer did not say; the reason.
    Failed(SharedString),
    /// It was posted, and the text was changed while it was on its way:
    /// the editor stays open with the newer text.
    PostedKeepingChanges,
}

impl PostOutcome {
    /// The line it shows.
    pub fn text(&self) -> SharedString {
        match self {
            Self::Failed(message) => message.clone(),
            Self::PostedKeepingChanges => "Posted. Your later changes are still here.".into(),
        }
    }

    /// Whether it says something went wrong (drawn in the danger color).
    pub fn is_failure(&self) -> bool {
        match self {
            Self::Failed(_) => true,
            Self::PostedKeepingChanges => false,
        }
    }
}
