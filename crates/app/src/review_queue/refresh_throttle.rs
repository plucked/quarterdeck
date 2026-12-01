use std::time::Duration;

use qd_github::GitHubError;

use crate::viewed_mark_sync::DEFAULT_THROTTLE_WAIT;

/// Whether GitHub throttled a queue refresh, and how long it asked to wait.
/// Carried out of the refresh's fetches so the schedule holds back even when
/// GitHub named no wait (its secondary limit often sends no `Retry-After`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshThrottle {
    /// No request was refused for its rate.
    NotThrottled,
    /// GitHub refused a request (a used-up budget or a slow-down), asking to
    /// wait `named_wait` when it said how long.
    Throttled { named_wait: Option<Duration> },
}

impl RefreshThrottle {
    /// What `error` says about throttling.
    pub fn of(error: &GitHubError) -> Self {
        if error.is_throttled() {
            Self::Throttled {
                named_wait: error.retry_after(),
            }
        } else {
            Self::NotThrottled
        }
    }

    /// What a failed refresh step says, when its error is GitHub's.
    pub fn of_failure(failure: &anyhow::Error) -> Self {
        failure
            .downcast_ref::<GitHubError>()
            .map_or(Self::NotThrottled, Self::of)
    }

    /// This throttling, or `other` when this one says nothing (the first
    /// throttle seen wins, keeping its wait).
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match self {
            Self::Throttled { .. } => self,
            Self::NotThrottled => other,
        }
    }

    /// How long the schedule holds back: GitHub's wait, or
    /// [`DEFAULT_THROTTLE_WAIT`] when it named none; nothing when not throttled.
    pub fn hold(self) -> Option<Duration> {
        match self {
            Self::NotThrottled => None,
            Self::Throttled { named_wait } => Some(named_wait.unwrap_or(DEFAULT_THROTTLE_WAIT)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throttle with a named wait holds that long; one without holds the
    /// default minute; no throttle holds nothing.
    #[test]
    fn holds_the_named_wait_or_a_minute() {
        let named = RefreshThrottle::of(&GitHubError::SlowDown {
            retry_after_seconds: Some(30),
        });
        assert_eq!(named.hold(), Some(Duration::from_secs(30)));
        let unnamed = RefreshThrottle::of(&GitHubError::SlowDown {
            retry_after_seconds: None,
        });
        assert_eq!(unnamed, RefreshThrottle::Throttled { named_wait: None });
        assert_eq!(unnamed.hold(), Some(Duration::from_secs(60)));
        let refused = RefreshThrottle::of(&GitHubError::Api {
            status: 500,
            body: String::new(),
        });
        assert_eq!(refused, RefreshThrottle::NotThrottled);
        assert_eq!(refused.hold(), None);
    }

    /// A throttle wrapped in a failure counts; another failure does not.
    #[test]
    fn a_failure_carries_its_throttle() {
        let throttled: anyhow::Error = GitHubError::SlowDown {
            retry_after_seconds: None,
        }
        .into();
        assert_eq!(
            RefreshThrottle::of_failure(&throttled.context("search")).hold(),
            Some(Duration::from_secs(60))
        );
        assert_eq!(
            RefreshThrottle::of_failure(&anyhow::anyhow!("offline")),
            RefreshThrottle::NotThrottled
        );
    }

    /// The first throttle seen wins over a later one or none.
    #[test]
    fn the_first_throttle_wins() {
        let first = RefreshThrottle::Throttled {
            named_wait: Some(Duration::from_secs(5)),
        };
        assert_eq!(first.or(RefreshThrottle::NotThrottled), first);
        assert_eq!(RefreshThrottle::NotThrottled.or(first), first);
        assert_eq!(
            first.or(RefreshThrottle::Throttled { named_wait: None }),
            first
        );
    }
}
