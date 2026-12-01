use std::time::Duration;

use super::send_outcome::SendOutcome;

/// How long to wait after throttling when GitHub did not say (its secondary
/// rate limit asks for at least a minute); also the queue refresh's hold.
pub const DEFAULT_THROTTLE_WAIT: Duration = Duration::from_secs(60);
/// The most throttled attempts in a row before a chunk is given up.
pub const MAX_THROTTLED_ATTEMPTS: u32 = 5;

/// What a send's outcome means for its chunk of marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendDecision {
    /// GitHub took the chunk: forget it and any earlier error.
    Done,
    /// Throttled: put the chunk back (newer wishes for its files win) and
    /// send again after `wait`.
    Requeue { wait: Duration },
    /// Throttled once too often in a row: GitHub throttles the token, so
    /// drop every waiting mark (all pull requests) and show `error` on each.
    GiveUp { error: String },
    /// Failed otherwise: drop the chunk and show `error`; sending it again
    /// would fail the same way.
    Drop { error: String },
}

/// Decides what `outcome` means, given how many throttled attempts came
/// right before it (`throttled_attempts`, reset by any other outcome). The
/// one place the retry policy lives: throttling waits GitHub's time (60 s
/// when it gave none) up to [`MAX_THROTTLED_ATTEMPTS`] attempts in a row.
pub fn decide_after_send(outcome: &SendOutcome, throttled_attempts: u32) -> SendDecision {
    match outcome {
        SendOutcome::Sent => SendDecision::Done,
        SendOutcome::Throttled {
            retry_after,
            message,
        } => match (throttled_attempts + 1).cmp(&MAX_THROTTLED_ATTEMPTS) {
            std::cmp::Ordering::Less => SendDecision::Requeue {
                wait: retry_after.unwrap_or(DEFAULT_THROTTLE_WAIT),
            },
            std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => SendDecision::GiveUp {
                error: message.clone(),
            },
        },
        SendOutcome::Failed(error) => SendDecision::Drop {
            error: error.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throttled(retry_after: Option<Duration>) -> SendOutcome {
        SendOutcome::Throttled {
            retry_after,
            message: "slow down".into(),
        }
    }

    /// Success is done; any other failure drops the chunk with its error.
    #[test]
    fn success_and_failure() {
        assert_eq!(decide_after_send(&SendOutcome::Sent, 3), SendDecision::Done);
        assert_eq!(
            decide_after_send(&SendOutcome::Failed("no access".into()), 0),
            SendDecision::Drop {
                error: "no access".into()
            }
        );
    }

    /// Throttling waits GitHub's time, or a minute when it gave none.
    #[test]
    fn throttling_waits() {
        assert_eq!(
            decide_after_send(&throttled(Some(Duration::from_secs(7))), 0),
            SendDecision::Requeue {
                wait: Duration::from_secs(7)
            }
        );
        assert_eq!(
            decide_after_send(&throttled(None), 0),
            SendDecision::Requeue {
                wait: DEFAULT_THROTTLE_WAIT
            }
        );
    }

    /// The fifth throttled attempt in a row gives the chunk up.
    #[test]
    fn throttling_gives_up_at_the_cap() {
        assert!(matches!(
            decide_after_send(&throttled(None), MAX_THROTTLED_ATTEMPTS - 2),
            SendDecision::Requeue { .. }
        ));
        assert_eq!(
            decide_after_send(&throttled(None), MAX_THROTTLED_ATTEMPTS - 1),
            SendDecision::GiveUp {
                error: "slow down".into()
            }
        );
    }
}
