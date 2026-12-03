use qd_github::GitHubError;

/// Whether a review submission's parts sit in a pending review on GitHub:
/// the viewer's pending review it went into, or one it created. When the
/// submission then fails, that review stays on GitHub with every part
/// GitHub took, seen only by the viewer, for them to submit or discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingReviewOnGitHub {
    /// None: the submission was one request, or failed before creating one.
    None,
    /// A pending review holds what GitHub took of the submission.
    Holding,
}

impl PendingReviewOnGitHub {
    /// The status line after the submission failed with `error`: the error,
    /// and, while a pending review holds what GitHub took, that it waits
    /// there and what to do with it.
    pub fn failure_status(self, error: &GitHubError) -> String {
        match self {
            Self::None => format!("{error:#}"),
            Self::Holding => format!(
                "{error:#}. What GitHub took waits in your pending review there: Submit again to finish it, or discard it."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure with a pending review on GitHub says what waits there and
    /// what to do; without one, only the error.
    #[test]
    fn says_what_a_pending_review_holds() {
        let error = GitHubError::ThreadNotCreated {
            path: "README.md".into(),
            line: None,
        };
        assert_eq!(
            PendingReviewOnGitHub::None.failure_status(&error),
            error.to_string()
        );
        let status = PendingReviewOnGitHub::Holding.failure_status(&error);
        assert!(status.starts_with(&error.to_string()));
        assert!(status.ends_with(
            ". What GitHub took waits in your pending review there: Submit again to finish it, or discard it."
        ));
    }
}
