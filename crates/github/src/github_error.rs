use crate::{GraphQlDataShape, GraphQlProblem};

/// Every way a GitHub call can fail.
#[derive(Debug, thiserror::Error)]
pub enum GitHubError {
    /// No token in `GITHUB_TOKEN`, the Keychain or the `gh` CLI.
    #[error("not signed in to GitHub (sign in from Settings → GitHub, or run `gh auth login`)")]
    NoToken,
    /// The login Keychain could not be read or written.
    #[error("Keychain error: {message}")]
    Keychain { message: String },
    /// The budget for this kind of request is used up until `resets_at`
    /// (seconds since the Unix epoch).
    #[error("GitHub {resource} rate limit reached; it refills in {} min", minutes_until(*resets_at))]
    RateLimited {
        resource: &'static str,
        resets_at: u64,
    },
    /// GitHub refused a burst of requests (its secondary rate limit) and
    /// asks to wait, `retry_after_seconds` when it says how long.
    #[error("GitHub asked Quarterdeck to slow down; it tries again {}", retry_wording(*retry_after_seconds))]
    SlowDown { retry_after_seconds: Option<u64> },
    /// The repository was renamed or transferred: asked for as `from`,
    /// GitHub answered for `to` (both `owner/name`).
    #[error("{from} is now {to}; change it in Settings → Repositories")]
    Moved { from: String, to: String },
    /// A pull request was asked for by number, and the number is an issue's.
    #[error("#{number} is an issue, not a pull request")]
    NotAPullRequest { number: u64 },
    /// GitHub answered with a non-success HTTP status; `body` as sent, shown
    /// by its `message` when it is GitHub's JSON error.
    #[error("GitHub API returned {status}: {}", api_message(body))]
    Api { status: u16, body: String },
    /// A GraphQL answer (status 200) with errors instead of data, or with
    /// neither: the errors' messages joined (`GitHub sent no data` when
    /// there were none), each error's type and depth in order (none when
    /// there were no errors), and what the answer held as data, so a caller
    /// can tell a refused request from one that ran. Shown as a 200 answer,
    /// as before it had a variant of its own.
    #[error("GitHub API returned 200: {message}")]
    GraphQl {
        message: String,
        problems: Vec<GraphQlProblem>,
        data: GraphQlDataShape,
    },
    /// The request did not complete (DNS, TLS, connection, body read).
    #[error("http error: {0}")]
    Http(#[from] ureq::Error),
    /// A file's text cannot be shown, and why: the file is binary, too
    /// large, missing or not a file (`reason` completes "the file …").
    #[error("the file {reason}")]
    NoFileText { reason: &'static str },
    /// More viewed marks were passed to one request than it may hold
    /// (`MAX_VIEWED_CHANGES_PER_REQUEST`); the caller splits them first.
    #[error("{count} viewed marks are too many for one request")]
    TooManyViewedChanges { count: usize },
    /// GitHub answered a request adding one conversation (to a pending
    /// review) with no conversation and no error: it created nothing. It
    /// answers so for a line outside every hunk of the file's diff, which
    /// its API does not take. `line` is the conversation's (last) line,
    /// `None` for one on the whole file.
    #[error("GitHub did not create the comment on {path}{}: it answered without a conversation and without an error", line_wording(*line))]
    ThreadNotCreated { path: String, line: Option<u32> },
    /// A review submission was refused before anything was sent: the
    /// viewer's pending review on GitHub belongs to another commit than the
    /// head the submission is pinned to, so its parts would mix revisions.
    #[error(
        "The pending review belongs to another revision. Finish or discard it before submitting this review."
    )]
    PendingReviewOfOtherRevision,
    /// The response body did not match the expected JSON shape.
    #[error("decode error: {0}")]
    Decode(#[from] serde_json::Error),
}

impl GitHubError {
    /// How long to wait before the next request: until a used-up budget
    /// refills, or as long as GitHub asked after a burst; `None` when that
    /// is unknown or already over.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        self.retry_after_from(unix_now())
    }

    /// How long to wait from `now` (seconds since the Unix epoch) before the
    /// next request; `retry_after` with the clock passed in, so it is testable.
    fn retry_after_from(&self, now: u64) -> Option<std::time::Duration> {
        match self {
            Self::RateLimited { resets_at, .. } => resets_at
                .checked_sub(now)
                .filter(|seconds| *seconds > 0)
                .map(std::time::Duration::from_secs),
            Self::SlowDown {
                retry_after_seconds: Some(seconds),
            } => Some(std::time::Duration::from_secs(*seconds)),
            _ => None,
        }
    }

    /// Whether GitHub refuses requests for now (a used-up budget or its
    /// secondary rate limit), so further requests would only be refused too.
    pub fn is_throttled(&self) -> bool {
        matches!(self, Self::RateLimited { .. } | Self::SlowDown { .. })
    }
}

/// Seconds since the Unix epoch now; 0 when the clock is before it.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Whole minutes from now until `unix_seconds`, rounded up; 0 when past.
fn minutes_until(unix_seconds: u64) -> u64 {
    unix_seconds.saturating_sub(unix_now()).div_ceil(60)
}

/// When the next attempt comes, after a secondary rate limit.
fn retry_wording(retry_after_seconds: Option<u64>) -> String {
    match retry_after_seconds {
        Some(seconds) => format!("after {} min", seconds.div_ceil(60).max(1)),
        None => "with the next refresh".to_owned(),
    }
}

/// ` line 12` after a conversation's path, or nothing for one on the file.
fn line_wording(line: Option<u32>) -> String {
    line.map_or_else(String::new, |line| format!(" line {line}"))
}

/// The `message` of GitHub's JSON error body, else the body as sent.
fn api_message(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|json| json.get("message")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| body.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An API error shows GitHub's message, not its JSON.
    #[test]
    fn shows_the_message_of_a_json_error() {
        let error = GitHubError::Api {
            status: 404,
            body: r#"{"message": "Not Found", "documentation_url": "https://docs"}"#.to_owned(),
        };
        assert_eq!(error.to_string(), "GitHub API returned 404: Not Found");
        let error = GitHubError::Api {
            status: 500,
            body: "oops".to_owned(),
        };
        assert_eq!(error.to_string(), "GitHub API returned 500: oops");
    }

    /// A conversation GitHub silently did not create names its file and line.
    #[test]
    fn a_thread_not_created_names_its_place() {
        let error = GitHubError::ThreadNotCreated {
            path: "src/a.rs".into(),
            line: Some(100),
        };
        assert!(
            error
                .to_string()
                .starts_with("GitHub did not create the comment on src/a.rs line 100:")
        );
        let error = GitHubError::ThreadNotCreated {
            path: "src/a.rs".into(),
            line: None,
        };
        assert!(
            error
                .to_string()
                .starts_with("GitHub did not create the comment on src/a.rs:")
        );
    }

    /// A used-up budget says to wait until it refills; one with an unknown
    /// or past reset, or another error, gives no wait.
    #[test]
    fn a_used_up_budget_waits_until_it_refills() {
        let now = 1_000_000;
        let rate_limited = |resets_at| GitHubError::RateLimited {
            resource: "core",
            resets_at,
        };
        assert_eq!(
            rate_limited(now + 600).retry_after_from(now),
            Some(std::time::Duration::from_secs(600))
        );
        assert_eq!(rate_limited(now).retry_after_from(now), None);
        assert_eq!(rate_limited(0).retry_after_from(now), None);
        let slow_down = GitHubError::SlowDown {
            retry_after_seconds: Some(60),
        };
        assert_eq!(
            slow_down.retry_after_from(now),
            Some(std::time::Duration::from_secs(60))
        );
        let slow_down = GitHubError::SlowDown {
            retry_after_seconds: None,
        };
        assert_eq!(slow_down.retry_after_from(now), None);
    }
}
