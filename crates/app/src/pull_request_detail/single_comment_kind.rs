use super::comment_editor::EditorTarget;

/// What an editor can post to GitHub right away, outside the review being
/// drafted: a new conversation (Comment now) or a reply (Reply now). Edits
/// of notes and of GitHub comments have no such action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleCommentKind {
    /// A new conversation on lines of the diff.
    Comment,
    /// A reply to a GitHub conversation.
    Reply,
}

impl SingleCommentKind {
    /// The kind an editor for `target` posts right away, if any.
    pub fn of(target: &EditorTarget) -> Option<Self> {
        match target {
            EditorTarget::NewComment { .. } => Some(Self::Comment),
            EditorTarget::Reply { .. } => Some(Self::Reply),
            EditorTarget::EditNote(_) | EditorTarget::EditGitHubComment { .. } => None,
        }
    }

    /// The button posting it right away.
    pub fn now_label(self) -> &'static str {
        match self {
            Self::Comment => "Comment now",
            Self::Reply => "Reply now",
        }
    }

    /// What the editor's two GitHub actions do.
    pub fn both_actions_hint(self) -> &'static str {
        match self {
            Self::Comment => "Add to review posts with your review. Comment now posts right away.",
            Self::Reply => "Add reply posts with your review. Reply now posts right away.",
        }
    }

    /// What it is called in a sentence.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Reply => "reply",
        }
    }

    /// Why it cannot be posted right away while the viewer has a pending
    /// review on GitHub: GitHub refuses a second review, and a reply
    /// without a review would join the pending one, unseen by others.
    pub fn pending_review_hint(self) -> &'static str {
        match self {
            Self::Comment => {
                "You have a pending review on GitHub, and GitHub refuses a comment outside it. Submit or discard it first."
            }
            Self::Reply => {
                "You have a pending review on GitHub; a single reply would join it. Submit or discard it first."
            }
        }
    }
}
