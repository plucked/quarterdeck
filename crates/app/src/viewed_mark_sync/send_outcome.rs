use std::time::Duration;

use qd_github::GitHubError;

/// How sending one chunk of viewed marks ended (the node id lookup included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    /// GitHub took every mark of the chunk.
    Sent,
    /// GitHub asked to wait: a used-up budget or a burst refused;
    /// `retry_after` when it said how long.
    Throttled {
        retry_after: Option<Duration>,
        message: String,
    },
    /// Any other failure, as the user reads it.
    Failed(String),
}

impl SendOutcome {
    /// The outcome of a send that returned `result`.
    pub fn of(result: Result<(), GitHubError>) -> Self {
        match result {
            Ok(()) => Self::Sent,
            Err(error) if error.is_throttled() => Self::Throttled {
                retry_after: error.retry_after(),
                message: error.to_string(),
            },
            Err(error) => Self::Failed(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Throttling keeps GitHub's wait; other errors are failures; success is sent.
    #[test]
    fn classifies_results() {
        assert_eq!(SendOutcome::of(Ok(())), SendOutcome::Sent);
        let throttled = SendOutcome::of(Err(GitHubError::SlowDown {
            retry_after_seconds: Some(30),
        }));
        assert!(matches!(
            throttled,
            SendOutcome::Throttled { retry_after: Some(wait), .. } if wait == Duration::from_secs(30)
        ));
        let failed = SendOutcome::of(Err(GitHubError::Api {
            status: 200,
            body: "Could not resolve to a node".into(),
        }));
        assert!(
            matches!(failed, SendOutcome::Failed(message) if message.contains("Could not resolve"))
        );
    }
}
