use gpui::SharedString;
use qd_github::{GitHubError, GraphQlDataShape, GraphQlProblem};

use super::failure_certainty::FailureCertainty;
use super::single_comment_kind::SingleCommentKind;

/// The HTTP statuses of a request GitHub refused (a client error): it did
/// not act. Every other failing status (a 5xx above all) may come after it acted.
const CLIENT_ERRORS: std::ops::RangeInclusive<u16> = 400..=499;

/// GraphQL error types GitHub gives when it refuses a request before or
/// instead of carrying it out: invalid input, a missing or unreadable
/// object, missing rights. An answer whose errors all have one of these
/// posted nothing. Anything else may have: an error without a type (GitHub's
/// own "Something went wrong while executing your query", sent when a
/// request ran too long, after which a mutation can still complete), a type
/// not listed here, or no errors and no data. The default is that it may
/// have been posted, since calling a stored comment "not posted" invites
/// posting it twice; throttling (`RATE_LIMITED`) is its own error already.
const REFUSAL_ERROR_TYPES: [&str; 5] = [
    "UNPROCESSABLE",
    "NOT_FOUND",
    "FORBIDDEN",
    "INSUFFICIENT_SCOPES",
    "UNAUTHENTICATED",
];

/// Words in an error message that say the request ran out of time or broke
/// while running, whatever its type: it may have completed.
const RUNNING_FAILURE_WORDS: [&str; 3] = ["timeout", "timed out", "something went wrong"];

/// The deepest a refusal may sit in the answer: the mutation field itself
/// (a path of one segment), or the request as a whole (no path). An error
/// deeper sits inside the result of a mutation that ran.
const MUTATION_FIELD_DEPTH: usize = 1;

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

    /// Whether GitHub may have stored the comment anyway. A clear refusal
    /// says no for sure: a refusal before sending (the pending-review read
    /// before a reply included), a 4xx status, throttling, or GraphQL errors
    /// with evidence that the mutation did not run (`graphql_certainty`). Everything else is unclear: a transport error or
    /// timeout, any other status (5xx, or a 200 answer that does not hold
    /// what was asked), an unreadable answer, and GraphQL errors without a
    /// type, of another type, or none at all.
    pub fn certainty(&self) -> FailureCertainty {
        match self {
            Self::NotSent(_) | Self::PendingReview => FailureCertainty::NotPosted,
            Self::GitHub(error) => match error {
                GitHubError::Api { status, .. } if CLIENT_ERRORS.contains(status) => {
                    FailureCertainty::NotPosted
                }
                GitHubError::GraphQl {
                    message,
                    problems,
                    data,
                } => graphql_certainty(message, problems, *data),
                GitHubError::Api { .. } | GitHubError::Http(_) | GitHubError::Decode(_) => {
                    FailureCertainty::MaybePosted
                }
                GitHubError::RateLimited { .. }
                | GitHubError::SlowDown { .. }
                | GitHubError::NoToken
                | GitHubError::Keychain { .. }
                | GitHubError::Moved { .. }
                | GitHubError::NotAPullRequest { .. }
                | GitHubError::NoFileText { .. }
                | GitHubError::TooManyViewedChanges { .. }
                | GitHubError::ThreadNotCreated { .. } => FailureCertainty::NotPosted,
            },
        }
    }
}

/// The certainty of a GraphQL error answer with `message`, its `problems`
/// and what it held as `data`. Posted nothing only with evidence that the
/// mutation did not run: at least one error; every error of a refusal type
/// (`REFUSAL_ERROR_TYPES`) and at the mutation field or above
/// (`MUTATION_FIELD_DEPTH`), none inside its result; no word of a timeout or
/// breakdown in the message; and no data, or the mutation's field `null`.
/// Anything else may have posted it: a refused field of a payload that came
/// back means the mutation ran.
fn graphql_certainty(
    message: &str,
    problems: &[GraphQlProblem],
    data: GraphQlDataShape,
) -> FailureCertainty {
    let is_refusal_at_mutation = |problem: &GraphQlProblem| {
        problem
            .kind
            .as_deref()
            .is_some_and(|kind| REFUSAL_ERROR_TYPES.contains(&kind))
            && problem.depth <= MUTATION_FIELD_DEPTH
    };
    let lowercase = message.to_lowercase();
    let speaks_of_running = RUNNING_FAILURE_WORDS
        .iter()
        .any(|words| lowercase.contains(words));
    let has_no_result = match data {
        GraphQlDataShape::Absent | GraphQlDataShape::AllFieldsNull => true,
        GraphQlDataShape::SomeFields | GraphQlDataShape::NotRead => false,
    };
    let is_refusal = !problems.is_empty()
        && problems.iter().all(is_refusal_at_mutation)
        && !speaks_of_running
        && has_no_result;
    if is_refusal {
        FailureCertainty::NotPosted
    } else {
        FailureCertainty::MaybePosted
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

    /// A GitHub answer with `status` and a JSON error body.
    fn api(status: u16) -> SinglePostFailure {
        SinglePostFailure::GitHub(GitHubError::Api {
            status,
            body: r#"{"message":"no"}"#.into(),
        })
    }

    /// A GraphQL error answer with `message`, errors of `kinds` at `depth`,
    /// and `data`, as `qd-github` decodes it from GitHub's JSON (its
    /// `graphql_response` tests decode these very shapes from literal answers).
    fn graphql(
        message: &str,
        kinds: &[Option<&str>],
        depth: usize,
        data: GraphQlDataShape,
    ) -> SinglePostFailure {
        SinglePostFailure::GitHub(GitHubError::GraphQl {
            message: message.into(),
            problems: kinds
                .iter()
                .map(|kind| GraphQlProblem {
                    kind: kind.map(str::to_owned),
                    depth,
                })
                .collect(),
            data,
        })
    }

    /// Answers saying no, and refusals before sending, posted nothing.
    #[test]
    fn clear_refusals_posted_nothing() {
        for failure in [
            api(403),
            api(404),
            api(422),
            // (a) `{"data": null, "errors": [{"type": "UNPROCESSABLE", …}]}`
            graphql(
                "One pending review per pull request",
                &[Some("UNPROCESSABLE")],
                0,
                GraphQlDataShape::Absent,
            ),
            // (b) `{"data": {"addPullRequestReview": null}, "errors": [{"type":
            // "UNPROCESSABLE", "path": ["addPullRequestReview"], …}]}`
            graphql(
                "no",
                &[Some("UNPROCESSABLE")],
                1,
                GraphQlDataShape::AllFieldsNull,
            ),
            graphql(
                "Could not resolve to a node",
                &[Some("NOT_FOUND"), Some("FORBIDDEN")],
                0,
                GraphQlDataShape::Absent,
            ),
            SinglePostFailure::GitHub(GitHubError::SlowDown {
                retry_after_seconds: Some(60),
            }),
            SinglePostFailure::GitHub(GitHubError::RateLimited {
                resource: "graphql",
                resets_at: 0,
            }),
            SinglePostFailure::PendingReview,
            SinglePostFailure::NotSent("GitHub is not connected.".into()),
            // `{"data": {"addPullRequestReviewThread": {"thread": null}}}`: no
            // error, yet nothing created (a line outside every hunk).
            SinglePostFailure::GitHub(GitHubError::ThreadNotCreated {
                path: "README.md".into(),
                line: Some(100),
            }),
        ] {
            assert_eq!(
                failure.certainty(),
                FailureCertainty::NotPosted,
                "{failure:?}"
            );
        }
    }

    /// A lost or late answer, a server error, an unreadable or empty answer,
    /// and GraphQL errors not all of a refusal type may have posted it.
    #[test]
    fn unclear_failures_may_have_posted() {
        let unreadable = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
        for failure in [
            api(200),
            api(500),
            api(502),
            api(599),
            // (c) `{"data": {"addPullRequestReview": {"pullRequestReview": null}},
            // "errors": [{"type": "FORBIDDEN", "path": ["addPullRequestReview",
            // "pullRequestReview"], …}]}`: the mutation ran.
            graphql(
                "denied",
                &[Some("FORBIDDEN")],
                2,
                GraphQlDataShape::SomeFields,
            ),
            // (d) An allowlisted type without a path, next to a result that came back.
            graphql(
                "denied",
                &[Some("FORBIDDEN")],
                0,
                GraphQlDataShape::SomeFields,
            ),
            // A refusal whose answer's data was not looked at.
            graphql("no", &[Some("UNPROCESSABLE")], 0, GraphQlDataShape::NotRead),
            // GitHub's answer to a query that ran too long: no type.
            graphql(
                "Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug.",
                &[None],
                0,
                GraphQlDataShape::Absent,
            ),
            // A refusal type, yet a message about a timeout.
            graphql(
                "Timeout on validation of query",
                &[Some("UNPROCESSABLE")],
                0,
                GraphQlDataShape::Absent,
            ),
            // No errors and no data.
            graphql("GitHub sent no data", &[], 0, GraphQlDataShape::Absent),
            // One error of a type not known as a refusal.
            graphql(
                "a; b",
                &[Some("NOT_FOUND"), Some("SOMETHING_NEW")],
                0,
                GraphQlDataShape::Absent,
            ),
            SinglePostFailure::GitHub(GitHubError::Http(ureq::Error::Timeout(
                ureq::Timeout::Global,
            ))),
            SinglePostFailure::GitHub(GitHubError::Http(ureq::Error::ConnectionFailed)),
            SinglePostFailure::GitHub(GitHubError::Decode(unreadable)),
        ] {
            assert_eq!(
                failure.certainty(),
                FailureCertainty::MaybePosted,
                "{failure:?}"
            );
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
