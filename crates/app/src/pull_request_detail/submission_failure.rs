use qd_github::GitHubError;

use super::failure_certainty::FailureCertainty;
use super::submission_progress::SubmissionProgress;
use crate::display_text::counted;

/// Characters a message may already end its last sentence with, so the
/// status line adds no second period.
const SENTENCE_ENDS: [char; 4] = ['.', '!', '?', '…'];

/// What a failed review submission left on GitHub before it failed, as
/// GitHub reported taking it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOnGitHub {
    /// Nothing: the submission failed before GitHub took a part of it (a
    /// pending review the viewer had before is as it was).
    Nothing,
    /// A pending review the submission started, holding none of its comments.
    EmptyPendingReview,
    /// This many of the reviewer's comments, in their pending review.
    Comments(usize),
}

impl LeftOnGitHub {
    /// What `progress` left on GitHub.
    fn of(progress: SubmissionProgress) -> Self {
        match (progress.comments_taken, progress.started_pending_review) {
            (0, false) => Self::Nothing,
            (0, true) => Self::EmptyPendingReview,
            (count, _) => Self::Comments(count),
        }
    }
}

/// How a review submission failed, decided once from its error and what it
/// had put on GitHub: a clear refusal of the failing request, or an unclear
/// failure after which GitHub may have carried it out anyway (a comment
/// added a second time on a retry, a review submitted).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmissionFailure {
    /// GitHub refused the failing request (or the app did, before sending):
    /// what it had taken before is all there is.
    Refused(LeftOnGitHub),
    /// The failing request's answer was lost, late or a server error: GitHub
    /// may have carried it out; the conversations are read again and Submit
    /// waits for that read.
    Unclear(LeftOnGitHub),
}

impl SubmissionFailure {
    /// Decides from the submission's `error` (`FailureCertainty::of`, as for
    /// a single comment) and its `progress`.
    pub fn decide(error: &GitHubError, progress: SubmissionProgress) -> Self {
        let left = LeftOnGitHub::of(progress);
        match FailureCertainty::of(error) {
            FailureCertainty::NotPosted => Self::Refused(left),
            FailureCertainty::MaybePosted => Self::Unclear(left),
        }
    }

    /// Whether GitHub may have carried out the failing request anyway.
    pub fn is_unclear(self) -> bool {
        match self {
            Self::Refused(_) => false,
            Self::Unclear(_) => true,
        }
    }

    /// The status line after the submission failed with `error`: the
    /// error; then, for an unclear failure, that GitHub may have taken it and
    /// to check before submitting again; then what waits in a pending review
    /// on GitHub because of this submission (its comments, and that
    /// discarding the review deletes them), only when this submission put
    /// something there.
    pub fn status(self, error: &GitHubError) -> String {
        let error = format!("{error:#}");
        match self {
            Self::Refused(LeftOnGitHub::Nothing) => error,
            Self::Refused(LeftOnGitHub::EmptyPendingReview) => format!(
                "{} A pending review was started on GitHub: Submit again to finish it, or discard it.",
                as_sentence(error)
            ),
            Self::Refused(LeftOnGitHub::Comments(count)) => format!(
                "{} Your pending review on GitHub holds {} from this review: Submit again to finish it, or discard it, which deletes {}.",
                as_sentence(error),
                counted(count, "comment", "comments"),
                deleted_comments(count)
            ),
            Self::Unclear(left) => {
                let warning = format!(
                    "{} GitHub may have taken it anyway: check the conversation on GitHub before submitting again.",
                    as_sentence(error)
                );
                match left {
                    LeftOnGitHub::Nothing => warning,
                    LeftOnGitHub::EmptyPendingReview => {
                        format!("{warning} A pending review was started there.")
                    }
                    LeftOnGitHub::Comments(count) => format!(
                        "{warning} Your pending review there holds at least {} from this review; discarding it deletes {}.",
                        counted(count, "comment", "comments"),
                        deleted_comments(count)
                    ),
                }
            }
        }
    }
}

/// `text` ending in exactly one sentence end: a period added unless it ends
/// in one already.
fn as_sentence(mut text: String) -> String {
    if !text.ends_with(SENTENCE_ENDS) {
        text.push('.');
    }
    text
}

/// What discarding the pending review deletes, after the count was said.
fn deleted_comments(count: usize) -> &'static str {
    match count {
        1 => "that comment",
        _ => "them",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clear refusal of the failing request.
    fn refused() -> GitHubError {
        GitHubError::Api {
            status: 422,
            body: r#"{"message":"Validation Failed"}"#.into(),
        }
    }

    /// A request given up after 30 s: unclear.
    fn timed_out() -> GitHubError {
        GitHubError::Http(ureq::Error::Timeout(ureq::Timeout::Global))
    }

    fn progress(started_pending_review: bool, comments_taken: usize) -> SubmissionProgress {
        SubmissionProgress {
            started_pending_review,
            comments_taken,
        }
    }

    /// The status line of `error` after `progress`.
    fn status(error: &GitHubError, progress: SubmissionProgress) -> String {
        SubmissionFailure::decide(error, progress).status(error)
    }

    /// A refusal before anything was taken says only the error, the
    /// refusal of a pending review on another revision included: nothing
    /// waits, whatever pending review the viewer had before.
    #[test]
    fn a_refusal_before_anything_was_taken_says_only_the_error() {
        assert_eq!(
            status(&refused(), progress(false, 0)),
            "GitHub API returned 422: Validation Failed"
        );
        let other_revision = GitHubError::PendingReviewOfOtherRevision;
        assert_eq!(
            SubmissionFailure::decide(&other_revision, progress(false, 0)),
            SubmissionFailure::Refused(LeftOnGitHub::Nothing)
        );
        assert_eq!(
            status(&other_revision, progress(false, 0)),
            "The pending review belongs to another revision. Finish or discard it before submitting this review."
        );
    }

    /// A refusal after GitHub took comments says how many wait in the
    /// pending review and that discarding it deletes them; a pending review
    /// started empty says only that it exists.
    #[test]
    fn a_refusal_after_comments_were_taken_counts_them() {
        assert_eq!(
            status(&refused(), progress(true, 2)),
            "GitHub API returned 422: Validation Failed. Your pending review on GitHub holds 2 comments from this review: Submit again to finish it, or discard it, which deletes them."
        );
        assert_eq!(
            status(&refused(), progress(false, 1)),
            "GitHub API returned 422: Validation Failed. Your pending review on GitHub holds 1 comment from this review: Submit again to finish it, or discard it, which deletes that comment."
        );
        assert_eq!(
            status(&refused(), progress(true, 0)),
            "GitHub API returned 422: Validation Failed. A pending review was started on GitHub: Submit again to finish it, or discard it."
        );
    }

    /// An unclear failure says GitHub may have taken it and to check the
    /// conversation before submitting again, then what this submission
    /// left in the pending review.
    #[test]
    fn an_unclear_failure_says_to_check_before_submitting_again() {
        let failure = SubmissionFailure::decide(&timed_out(), progress(false, 0));
        assert!(failure.is_unclear());
        assert_eq!(
            failure.status(&timed_out()),
            "http error: timeout: global. GitHub may have taken it anyway: check the conversation on GitHub before submitting again."
        );
        assert_eq!(
            status(&timed_out(), progress(true, 3)),
            "http error: timeout: global. GitHub may have taken it anyway: check the conversation on GitHub before submitting again. Your pending review there holds at least 3 comments from this review; discarding it deletes them."
        );
        assert_eq!(
            status(&timed_out(), progress(true, 0)),
            "http error: timeout: global. GitHub may have taken it anyway: check the conversation on GitHub before submitting again. A pending review was started there."
        );
        let server_error = GitHubError::Api {
            status: 502,
            body: "Bad gateway".into(),
        };
        assert!(SubmissionFailure::decide(&server_error, progress(false, 0)).is_unclear());
    }

    /// An error already ending its sentence gets no second period.
    #[test]
    fn never_doubles_a_period() {
        let ends_in_period = GitHubError::GraphQl {
            message: "Line could not be resolved.".into(),
            problems: vec![qd_github::GraphQlProblem {
                kind: Some("UNPROCESSABLE".into()),
                depth: 1,
            }],
            data: qd_github::GraphQlDataShape::AllFieldsNull,
        };
        assert_eq!(
            status(&ends_in_period, progress(true, 1)),
            "GitHub API returned 200: Line could not be resolved. Your pending review on GitHub holds 1 comment from this review: Submit again to finish it, or discard it, which deletes that comment."
        );
    }
}
