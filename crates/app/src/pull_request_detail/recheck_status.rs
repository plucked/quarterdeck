use super::recheck_failure::RecheckFailure;

/// Where the shown pull request's re-checks stand between queue refreshes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecheckStatus {
    /// Nothing waits: the next refresh's re-check decides afresh.
    #[default]
    Ready,
    /// A refresh asked while the files loaded or a comment was being
    /// written; the re-check runs once that ends.
    Waiting,
    /// GitHub answered 404 or 410 for the commits: refreshes stop
    /// re-checking until another selection, a newer version of it, or a
    /// later successful check.
    Gone,
}

impl RecheckStatus {
    /// After GitHub answered with the commits, or a newer version of the
    /// pull request shows: it is there, so re-checks resume; a re-check
    /// waiting for a load or an editor keeps waiting.
    #[must_use]
    pub fn after_success(self) -> Self {
        match self {
            Self::Gone => Self::Ready,
            Self::Ready | Self::Waiting => self,
        }
    }

    /// After a check of the commits failed as `failure`: a 404 or 410 stops
    /// re-checks, any other failure leaves the status as it was.
    #[must_use]
    pub fn after_failure(self, failure: RecheckFailure) -> Self {
        match failure {
            RecheckFailure::Gone => Self::Gone,
            RecheckFailure::Passing => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 404/410 stops re-checks; a later success lifts it; other failures
    /// and successes leave a waiting re-check waiting.
    #[test]
    fn gone_lasts_until_a_success() {
        let gone = RecheckStatus::Ready.after_failure(RecheckFailure::Gone);
        assert_eq!(gone, RecheckStatus::Gone);
        assert_eq!(
            gone.after_failure(RecheckFailure::Passing),
            RecheckStatus::Gone
        );
        assert_eq!(gone.after_success(), RecheckStatus::Ready);
        assert_eq!(
            RecheckStatus::Waiting.after_success(),
            RecheckStatus::Waiting
        );
        assert_eq!(
            RecheckStatus::Waiting.after_failure(RecheckFailure::Passing),
            RecheckStatus::Waiting
        );
        assert_eq!(RecheckStatus::Ready.after_success(), RecheckStatus::Ready);
    }
}
