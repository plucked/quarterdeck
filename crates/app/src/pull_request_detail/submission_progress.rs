use qd_github::SubmittedPart;

/// What one review submission has put on GitHub so far, as GitHub reported
/// taking it: whether it started a pending review, and how many of the
/// reviewer's comments (new conversations and replies) went into one. A
/// pending review the viewer had before counts for nothing here: what it
/// already held is not this submission's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubmissionProgress {
    /// The submission created a pending review on GitHub.
    pub started_pending_review: bool,
    /// The reviewer's comments GitHub took into a pending review (the
    /// one-request route reports its conversations only once the review is
    /// submitted, so they are never counted for a failure).
    pub comments_taken: usize,
}

impl SubmissionProgress {
    /// Counts `part`, which GitHub just took.
    pub fn record(&mut self, part: SubmittedPart) {
        match part {
            SubmittedPart::PendingReview => self.started_pending_review = true,
            SubmittedPart::Thread(_) | SubmittedPart::Reply(_) => self.comments_taken += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new pending review is noted; conversations and replies are counted.
    #[test]
    fn records_what_github_took() {
        let mut progress = SubmissionProgress::default();
        for part in [
            SubmittedPart::PendingReview,
            SubmittedPart::Thread(0),
            SubmittedPart::Thread(2),
            SubmittedPart::Reply(0),
        ] {
            progress.record(part);
        }
        assert_eq!(
            progress,
            SubmissionProgress {
                started_pending_review: true,
                comments_taken: 3,
            }
        );
    }
}
