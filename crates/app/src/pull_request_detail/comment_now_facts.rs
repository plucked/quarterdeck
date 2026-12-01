use qd_cache::NoteDestination;

use super::conversations_read::ConversationsRead;
use super::github_connection::GitHubConnection;
use super::review_target::ReviewTarget;
use super::single_comment_kind::SingleCommentKind;
use super::single_post_activity::SinglePostActivity;

/// What the detail knows about the open editor when deciding whether it
/// offers to post right away: the input of `CommentNow::decide`.
#[derive(Clone, Copy)]
pub struct CommentNowFacts<'detail> {
    /// What the editor could post right away; `None` for an edit.
    pub kind: Option<SingleCommentKind>,
    /// Where the editor's text goes: a GitHub draft or a local note.
    pub destination: NoteDestination,
    /// What the shown files are of: a single pull request (layer) or a
    /// combined range.
    pub target: &'detail ReviewTarget,
    /// Whether a GitHub client exists.
    pub connection: GitHubConnection,
    /// How far GitHub's conversations are read, and the pending review.
    pub conversations: ConversationsRead,
    /// The editor holds only whitespace.
    pub is_empty: bool,
    /// Whether a single comment is being posted, and from which editor.
    pub posting: SinglePostActivity,
    /// The review is being submitted.
    pub is_submitting: bool,
    /// A post failed unclearly and the re-read of the conversations that
    /// follows it has not finished.
    pub is_checking_failed_post: bool,
}
