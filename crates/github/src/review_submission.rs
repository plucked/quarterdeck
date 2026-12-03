use crate::{LineSide, ReviewEvent};

/// A review to submit: the verdict, its summary, new conversations on the
/// diff and replies to existing ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewSubmission {
    pub head_sha: String,
    pub event: ReviewEvent,
    /// Markdown; may be empty when there are comments.
    pub body: String,
    pub threads: Vec<NewReviewThread>,
    pub replies: Vec<NewThreadReply>,
}

/// A new conversation in file `path`, on lines of the diff or on the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReviewThread {
    pub path: String,
    pub subject: NewThreadSubject,
    pub body: String,
}

/// What a new conversation is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewThreadSubject {
    /// Lines of the diff, which must lie in one hunk of the file's diff on
    /// their side: GitHub's API takes no line elsewhere.
    Lines(ThreadLines),
    /// The file as a whole (`subjectType: FILE`), for what lies beyond the
    /// diff's hunks; its body says which lines it is about.
    File,
}

/// The lines of a new conversation: line `line` of `side`, or lines
/// `start_line..=line` (GitHub's coordinates: `line`, `startLine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadLines {
    pub side: LineSide,
    pub line: u32,
    pub start_line: Option<u32>,
}

impl NewThreadSubject {
    /// The (last) line it is on; `None` on the file.
    pub fn line(self) -> Option<u32> {
        match self {
            Self::Lines(lines) => Some(lines.line),
            Self::File => None,
        }
    }
}

/// A reply to an existing conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewThreadReply {
    pub thread_id: String,
    pub body: String,
}

/// One part of a submission that GitHub took, reported as it happens so a
/// failure later does not post it twice on a retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmittedPart {
    /// A pending review was created for the submission's parts: should a
    /// later part or the submission itself fail, it stays on GitHub with
    /// what it took, for the viewer to submit or discard.
    PendingReview,
    /// `threads[index]` is on GitHub.
    Thread(usize),
    /// `replies[index]` is on GitHub.
    Reply(usize),
}
