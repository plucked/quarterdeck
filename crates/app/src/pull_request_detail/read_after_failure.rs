use super::failure_certainty::FailureCertainty;
use super::single_post_failure::SinglePostFailure;

/// Whether the conversations are read again after a single comment's post
/// failed, and whether Comment now waits for that read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadAfterFailure {
    /// Read, and hold Comment now until the read ends: GitHub may have
    /// stored the comment, and a retry before the read shows it could post
    /// it twice.
    Gated,
    /// Read without holding anything: GitHub refused it and may know
    /// something the decision does not (a pending review it just named, or
    /// the one the read before a reply just found), which the read makes
    /// known, so Comment now explains it instead of failing again.
    Plain,
    /// Do not read: the app refused before sending (GitHub said nothing
    /// new), or GitHub asked to wait, and a request now would only be
    /// refused too (and can stretch the wait).
    Nothing,
}

impl ReadAfterFailure {
    /// Decides from the failure and its certainty.
    pub fn decide(failure: &SinglePostFailure) -> Self {
        match (failure.certainty(), failure) {
            (FailureCertainty::MaybePosted, _) => Self::Gated,
            (FailureCertainty::NotPosted, SinglePostFailure::NotSent(_)) => Self::Nothing,
            (FailureCertainty::NotPosted, SinglePostFailure::PendingReview) => Self::Plain,
            (FailureCertainty::NotPosted, SinglePostFailure::GitHub(error)) => {
                if error.is_throttled() {
                    Self::Nothing
                } else {
                    Self::Plain
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{GitHubError, GraphQlDataShape, GraphQlProblem};

    use super::*;

    /// An unclear failure gates Comment now on the read.
    #[test]
    fn an_unclear_failure_reads_and_waits() {
        let timed_out = SinglePostFailure::GitHub(GitHubError::Http(ureq::Error::Timeout(
            ureq::Timeout::Global,
        )));
        assert_eq!(
            ReadAfterFailure::decide(&timed_out),
            ReadAfterFailure::Gated
        );
    }

    /// A refusal from GitHub, and the pending review the read before a
    /// reply found, read without holding anything.
    #[test]
    fn a_refusal_from_github_reads_plainly() {
        let refused = SinglePostFailure::GitHub(GitHubError::GraphQl {
            message: "One pending review per pull request".into(),
            problems: vec![GraphQlProblem {
                kind: Some("UNPROCESSABLE".into()),
                depth: 1,
            }],
            data: GraphQlDataShape::AllFieldsNull,
        });
        assert_eq!(ReadAfterFailure::decide(&refused), ReadAfterFailure::Plain);
        let client_error = SinglePostFailure::GitHub(GitHubError::Api {
            status: 422,
            body: "{}".into(),
        });
        assert_eq!(
            ReadAfterFailure::decide(&client_error),
            ReadAfterFailure::Plain
        );
        assert_eq!(
            ReadAfterFailure::decide(&SinglePostFailure::PendingReview),
            ReadAfterFailure::Plain
        );
    }

    /// Throttling and the app's own refusals read nothing.
    #[test]
    fn throttling_and_refusals_before_sending_read_nothing() {
        for failure in [
            SinglePostFailure::GitHub(GitHubError::SlowDown {
                retry_after_seconds: Some(60),
            }),
            SinglePostFailure::GitHub(GitHubError::RateLimited {
                resource: "graphql",
                resets_at: 0,
            }),
            SinglePostFailure::NotSent("GitHub is not connected.".into()),
            SinglePostFailure::unsent_after_pending_review_read(&GitHubError::Http(
                ureq::Error::ConnectionFailed,
            )),
        ] {
            assert_eq!(
                ReadAfterFailure::decide(&failure),
                ReadAfterFailure::Nothing,
                "{failure:?}"
            );
        }
    }
}
