use super::comment_now::CommentNow;
use super::comment_now_block::CommentNowBlock;
use super::post_outcome::PostOutcome;
use super::single_comment_actions::MAY_HAVE_BEEN_POSTED;
use super::single_comment_kind::SingleCommentKind;

/// What an editor's line before its buttons says about its Comment now,
/// when there is something to say: the outcome of the last try, the
/// warning that it may have been posted, and, while the conversations are
/// read again after an unclear failure, that this is why it waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostReport {
    pub text: String,
    /// Something went wrong or may have: drawn in the danger color.
    pub is_alarming: bool,
}

impl PostReport {
    /// The report of an editor posting `kind` that shows `outcome` and,
    /// when `may_have_been_posted`, the warning; with the action `now`.
    /// `None` when neither is there: the line then explains the actions.
    pub fn of(
        outcome: Option<&PostOutcome>,
        may_have_been_posted: bool,
        now: CommentNow,
        kind: SingleCommentKind,
    ) -> Option<Self> {
        // The outcome, then the warning (which typing does not clear).
        let mut parts: Vec<String> = outcome
            .map(|outcome| outcome.text().to_string())
            .into_iter()
            .collect();
        if may_have_been_posted {
            parts.push(MAY_HAVE_BEEN_POSTED.to_owned());
        }
        if parts.is_empty() {
            return None;
        }

        // While the check runs, the reason the button waits too.
        if let (CommentNow::Blocked(CommentNowBlock::CheckingFailedPost), Some(checking)) =
            (now, now.hint(kind))
        {
            parts.push(checking.to_owned());
        }
        Some(Self {
            text: parts.join(" "),
            is_alarming: may_have_been_posted || outcome.is_some_and(PostOutcome::is_failure),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMENT: SingleCommentKind = SingleCommentKind::Comment;
    const CHECKING: CommentNow = CommentNow::Blocked(CommentNowBlock::CheckingFailedPost);

    /// Nothing to report leaves the line to the hint.
    #[test]
    fn nothing_to_report() {
        assert_eq!(PostReport::of(None, false, CHECKING, COMMENT), None);
        assert_eq!(
            PostReport::of(None, false, CommentNow::Ready, COMMENT),
            None
        );
    }

    /// A clear refusal says why, in the danger color, without the warning.
    #[test]
    fn a_refusal_says_why() {
        let refused = PostOutcome::Failed("GitHub API returned 422: no".into());
        assert_eq!(
            PostReport::of(Some(&refused), false, CommentNow::Ready, COMMENT),
            Some(PostReport {
                text: "GitHub API returned 422: no".into(),
                is_alarming: true,
            })
        );
    }

    /// An unclear failure shows the reason, the warning, and while the
    /// conversations are read again, why the button waits.
    #[test]
    fn an_unclear_failure_warns_and_says_why_it_waits() {
        let timed_out = PostOutcome::Failed("http error: timeout: global".into());
        let report = PostReport::of(Some(&timed_out), true, CHECKING, COMMENT).unwrap();
        assert_eq!(
            report.text,
            format!(
                "http error: timeout: global {MAY_HAVE_BEEN_POSTED} Checking whether GitHub received it…"
            )
        );
        assert!(report.is_alarming);
        let after_check = PostReport::of(Some(&timed_out), true, CommentNow::Ready, COMMENT);
        assert!(!after_check.unwrap().text.contains("Checking"));
    }

    /// Typing clears the outcome but not the warning, which stays alarming.
    #[test]
    fn the_warning_outlives_the_outcome() {
        assert_eq!(
            PostReport::of(None, true, CHECKING, COMMENT),
            Some(PostReport {
                text: format!("{MAY_HAVE_BEEN_POSTED} Checking whether GitHub received it…"),
                is_alarming: true,
            })
        );
    }

    /// A post that went through while the text changed is reported quietly.
    #[test]
    fn a_post_with_later_changes_is_quiet() {
        let posted = PostOutcome::PostedKeepingChanges;
        let report = PostReport::of(Some(&posted), false, CommentNow::Ready, COMMENT).unwrap();
        assert!(!report.is_alarming);
    }
}
