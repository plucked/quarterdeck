use gpui::SharedString;
use qd_github::GitHubError;

use super::failure_certainty::FailureCertainty;
use super::single_comment_kind::SingleCommentKind;

/// Why a single comment or reply was not posted, or may not have been.
#[derive(Debug)]
pub enum SinglePostFailure {
    /// Refused before anything was sent (no client, lines of another
    /// revision, commits or conversations not read yet); the reason.
    NotSent(SharedString),
    /// Read right before a reply: the viewer has a pending review on
    /// GitHub, which the reply would join; nothing was sent.
    PendingReview,
    /// A request failed or was given up (30 s).
    GitHub(GitHubError),
}

impl SinglePostFailure {
    /// The failure of the pending-review read before a reply: the reply was
    /// not sent, whatever the read's error says about the read itself.
    pub fn unsent_after_pending_review_read(error: &GitHubError) -> Self {
        Self::NotSent(format!("Could not check for a pending review: {error:#}").into())
    }

    /// What the reader is told about it, for a post of `kind`.
    pub fn message(&self, kind: SingleCommentKind) -> SharedString {
        match self {
            Self::NotSent(reason) => reason.clone(),
            Self::PendingReview => kind.pending_review_hint().into(),
            Self::GitHub(error) => format!("{error:#}").into(),
        }
    }

    /// Whether GitHub may have stored the comment anyway. A refusal before
    /// sending (the pending-review read before a reply included) says no
    /// for sure; a GitHub error is classified as every failed write to
    /// GitHub is (`FailureCertainty::of`).
    pub fn certainty(&self) -> FailureCertainty {
        match self {
            Self::NotSent(_) | Self::PendingReview => FailureCertainty::NotPosted,
            Self::GitHub(error) => FailureCertainty::of(error),
        }
    }
}

impl From<GitHubError> for SinglePostFailure {
    fn from(error: GitHubError) -> Self {
        Self::GitHub(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Refusals before sending posted nothing; a GitHub error is
    /// classified as any failed write to GitHub is.
    #[test]
    fn refusals_before_sending_posted_nothing_and_errors_are_classified() {
        assert_eq!(
            SinglePostFailure::PendingReview.certainty(),
            FailureCertainty::NotPosted
        );
        assert_eq!(
            SinglePostFailure::NotSent("GitHub is not connected.".into()).certainty(),
            FailureCertainty::NotPosted
        );
        for error in [
            GitHubError::Api {
                status: 422,
                body: r#"{"message":"no"}"#.into(),
            },
            GitHubError::Api {
                status: 502,
                body: "Bad gateway".into(),
            },
            GitHubError::Http(ureq::Error::Timeout(ureq::Timeout::Global)),
        ] {
            let expected = FailureCertainty::of(&error);
            assert_eq!(SinglePostFailure::GitHub(error).certainty(), expected);
        }
    }

    /// A failed pending-review read before a reply sent nothing, even a
    /// timeout, and says what failed.
    #[test]
    fn a_failed_read_before_a_reply_sent_nothing() {
        let failure = SinglePostFailure::unsent_after_pending_review_read(&GitHubError::Http(
            ureq::Error::Timeout(ureq::Timeout::Global),
        ));
        assert_eq!(failure.certainty(), FailureCertainty::NotPosted);
        assert!(
            failure
                .message(SingleCommentKind::Reply)
                .starts_with("Could not check for a pending review: ")
        );
    }
}
