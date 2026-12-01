/// Why Comment now / Reply now shows but cannot be used yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentNowBlock {
    /// Nothing is written.
    EmptyText,
    /// The last read review state says the viewer has a pending review on
    /// GitHub, which a single comment or reply would join.
    PendingReview,
    /// GitHub's conversations are being read, so whether the viewer has a
    /// pending review is not known yet.
    ReadingConversations,
    /// GitHub's conversations could not be read: a pending review is not
    /// ruled out, and a new conversation lacks the pull request's node id.
    ConversationsUnreadable,
    /// A comment typed in another editor is still being posted; one at a time.
    AnotherPosting,
    /// The review is being submitted: it may hold a pending review on
    /// GitHub meanwhile, which a single comment would collide with.
    Submitting,
    /// A post failed unclearly (its answer was lost), and the conversations
    /// are being read again to see whether GitHub took it anyway; trying
    /// again before that could post it twice.
    CheckingFailedPost,
}
