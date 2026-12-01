/// What a failed post says about GitHub's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCertainty {
    /// A clear refusal: GitHub answered no, or nothing was sent. Nothing was posted.
    NotPosted,
    /// Unclear: the answer was lost, late, a server error or unreadable;
    /// GitHub may have stored the comment.
    MaybePosted,
}
