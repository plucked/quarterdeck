use qd_github::GitHubError;

/// HTTP statuses saying the pull request is not there for this token:
/// deleted or transferred (404 also when access was lost), or gone for good.
const NOT_FOUND: u16 = 404;
const GONE: u16 = 410;

/// What a failed check of the shown commits means for the next re-checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecheckFailure {
    /// GitHub answered 404 or 410: asking again is unlikely to succeed, so
    /// refreshes stop re-checking until another selection, a newer version
    /// of it or a later successful check.
    Gone,
    /// Anything else (network, throttling, a server error): the next
    /// refresh asks again.
    Passing,
}

impl RecheckFailure {
    /// What `error`, from a check of the shown commits, means.
    pub fn of(error: &anyhow::Error) -> Self {
        match error.downcast_ref::<GitHubError>() {
            Some(GitHubError::Api {
                status: NOT_FOUND | GONE,
                ..
            }) => Self::Gone,
            Some(_) | None => Self::Passing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An API answer with `status`.
    fn api(status: u16) -> anyhow::Error {
        GitHubError::Api {
            status,
            body: String::new(),
        }
        .into()
    }

    /// 404 and 410 stop the re-checks; other failures do not.
    #[test]
    fn only_not_found_and_gone_stop_rechecks() {
        assert_eq!(RecheckFailure::of(&api(404)), RecheckFailure::Gone);
        assert_eq!(RecheckFailure::of(&api(410)), RecheckFailure::Gone);
        assert_eq!(RecheckFailure::of(&api(500)), RecheckFailure::Passing);
        assert_eq!(RecheckFailure::of(&api(403)), RecheckFailure::Passing);
        let throttled: anyhow::Error = GitHubError::SlowDown {
            retry_after_seconds: Some(60),
        }
        .into();
        assert_eq!(RecheckFailure::of(&throttled), RecheckFailure::Passing);
        assert_eq!(
            RecheckFailure::of(&anyhow::anyhow!("offline")),
            RecheckFailure::Passing
        );
    }
}
