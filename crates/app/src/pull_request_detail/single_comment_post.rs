use gpui::{EntityId, Task};
use qd_cache::{ReviewNote, ReviewScope};
use qd_github::PullRequestRevision;

use super::single_comment_kind::SingleCommentKind;

/// A single comment or reply on its way to GitHub (Comment now / Reply
/// now). It has a slot of its own in the review pane, never replaced by
/// another action and kept when another review shows, so a request already
/// sent always reports back and a second one cannot start meanwhile. It
/// carries everything its answer needs once the editor is gone: what to
/// keep as a draft if it fails, and whose review it belongs to.
pub struct SingleCommentPost {
    /// The text area of the editor it was typed in, which identifies that editor.
    pub editor: EntityId,
    /// The review it goes to: whose comments, at which shown revision.
    pub scope: ReviewScope,
    pub revision: Option<PullRequestRevision>,
    /// The pull request's number, to name it in a status line.
    pub pull_request_number: u64,
    /// A comment or a reply.
    pub kind: SingleCommentKind,
    /// The GitHub draft ⌘↩ would have made of it (scope, path, lines or
    /// conversation, the revision its lines are of); its body is the text
    /// posted. Kept as a draft when posting fails and the editor is gone.
    pub draft: ReviewNote,
    /// The request, then taking in its answer.
    pub task: Task<()>,
}

impl SingleCommentPost {
    /// Whether it was posted to the review that shows now (`scope` at
    /// `revision`): only then is that review read again after the answer.
    pub fn is_for(
        &self,
        scope: Option<&ReviewScope>,
        revision: Option<&PullRequestRevision>,
    ) -> bool {
        scope == Some(&self.scope) && revision == self.revision.as_ref()
    }
}
