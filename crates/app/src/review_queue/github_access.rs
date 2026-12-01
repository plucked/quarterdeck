use std::time::Instant;

use qd_github::GitHubClient;

use super::refresh_schedule::RefreshSchedule;

/// Whether the queue may ask GitHub now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitHubAccess {
    /// A client is there and GitHub accepts requests.
    Client,
    /// GitHub asked to wait (a used-up budget, or a `retry-after`), and the
    /// refresh schedule holds back until then: asking now only fails.
    Throttled,
    /// No client (no token): the app shows cached data only and asks nothing.
    CachedOnly,
}

impl GitHubAccess {
    /// The access at `now`, from the services' `github` and the refresh
    /// schedule's hold (recorded first when a refresh just ended).
    pub fn at(
        github: &Result<GitHubClient, String>,
        schedule: &RefreshSchedule,
        now: Instant,
    ) -> Self {
        match (github, schedule.is_held(now)) {
            (Err(_), _) => Self::CachedOnly,
            (Ok(_), true) => Self::Throttled,
            (Ok(_), false) => Self::Client,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A held schedule throttles a client; without a client nothing is asked.
    #[test]
    fn a_held_schedule_throttles() {
        let now = Instant::now();
        let client: Result<GitHubClient, String> = Ok(GitHubClient::new("token"));
        let mut schedule = RefreshSchedule::default();
        assert_eq!(
            GitHubAccess::at(&client, &schedule, now),
            GitHubAccess::Client
        );
        schedule.hold_until(now + Duration::from_secs(60));
        assert_eq!(
            GitHubAccess::at(&client, &schedule, now),
            GitHubAccess::Throttled
        );
        assert_eq!(
            GitHubAccess::at(&Err("no token".into()), &schedule, now),
            GitHubAccess::CachedOnly
        );
    }
}
