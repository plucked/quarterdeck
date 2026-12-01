use super::review_comments::ReviewComments;

/// How far the shown pull request's GitHub conversations are read, and
/// whether the last read state holds a pending review of the viewer's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationsRead {
    /// Not read yet (also without a GitHub client, which never reads them).
    Reading,
    /// The read failed and nothing was read before.
    Unreadable,
    /// Read: the viewer has no pending review on GitHub.
    WithoutPendingReview,
    /// Read: the viewer has a pending review on GitHub (made on the web, or
    /// left by a submission that failed halfway).
    WithPendingReview,
}

impl ConversationsRead {
    /// What `comments` know: the last read state counts while a newer read
    /// runs or after one failed.
    pub fn of(comments: &ReviewComments) -> Self {
        match (&comments.github, &comments.github_error) {
            (Some(state), _) => match state.pending_review_id {
                Some(_) => Self::WithPendingReview,
                None => Self::WithoutPendingReview,
            },
            (None, Some(_)) => Self::Unreadable,
            (None, None) => Self::Reading,
        }
    }
}
