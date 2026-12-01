use qd_cache::NoteDestination;

use super::comment_now_block::CommentNowBlock;
use super::comment_now_facts::CommentNowFacts;
use super::conversations_read::ConversationsRead;
use super::github_connection::GitHubConnection;
use super::review_target::ReviewTarget;
use super::single_comment_kind::SingleCommentKind;
use super::single_post_activity::SinglePostActivity;

/// Whether the open editor offers Comment now / Reply now (posting one
/// comment or reply to GitHub right away, outside the drafted review), and
/// whether it can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentNow {
    /// Not offered: an edit, a local note, or a combined review.
    Absent,
    /// Offered and usable. Without a GitHub client it is usable too, and
    /// using it says GitHub is not connected.
    Ready,
    /// The editor's text is being posted: both actions wait.
    Posting,
    /// Offered but not usable now, for this reason.
    Blocked(CommentNowBlock),
}

impl CommentNow {
    /// Decides from the open editor, where its text goes, what shows, the
    /// connection, the conversations read, the text and what is in flight.
    pub fn decide(facts: &CommentNowFacts) -> Self {
        match (facts.kind, facts.destination, facts.target) {
            (None, _, _)
            | (Some(_), NoteDestination::Local, _)
            | (
                Some(_),
                NoteDestination::GitHub,
                ReviewTarget::Combined(_) | ReviewTarget::AwaitingStack,
            ) => Self::Absent,
            (Some(_), NoteDestination::GitHub, ReviewTarget::Layer) => Self::offered(facts),
        }
    }

    /// How an offered action stands while something is in flight: a post
    /// (this editor's or another's), the review's submission, or the check
    /// after an unclear failure; else as the conversations and text say.
    fn offered(facts: &CommentNowFacts) -> Self {
        use SinglePostActivity::{AnotherEditor, Idle, ThisEditor};
        match (
            facts.posting,
            facts.is_submitting,
            facts.is_checking_failed_post,
        ) {
            (ThisEditor, _, _) => Self::Posting,
            (AnotherEditor, _, _) => Self::Blocked(CommentNowBlock::AnotherPosting),
            (Idle, true, _) => Self::Blocked(CommentNowBlock::Submitting),
            (Idle, false, true) => Self::Blocked(CommentNowBlock::CheckingFailedPost),
            (Idle, false, false) => Self::when_idle(facts),
        }
    }

    /// How an offered action stands with nothing in flight. GitHub's own
    /// interface hides its single comment once a review is started: with a
    /// pending review GitHub refuses a second review, and a reply without a
    /// review id would join the pending one, unseen by others until it is
    /// submitted.
    fn when_idle(facts: &CommentNowFacts) -> Self {
        use ConversationsRead::{Reading, Unreadable, WithPendingReview, WithoutPendingReview};
        use GitHubConnection::{Connected, Offline};
        match (facts.conversations, facts.is_empty, facts.connection) {
            (WithPendingReview, _, _) => Self::Blocked(CommentNowBlock::PendingReview),
            (Reading | Unreadable | WithoutPendingReview, true, _) => {
                Self::Blocked(CommentNowBlock::EmptyText)
            }
            // Without a client nothing is ever read; posting then says GitHub is not connected.
            (WithoutPendingReview, false, _) | (Reading | Unreadable, false, Offline) => {
                Self::Ready
            }
            (Reading, false, Connected) => Self::Blocked(CommentNowBlock::ReadingConversations),
            (Unreadable, false, Connected) => {
                Self::Blocked(CommentNowBlock::ConversationsUnreadable)
            }
        }
    }

    /// Whether the action shows at all.
    pub fn is_offered(self) -> bool {
        self != Self::Absent
    }

    /// The line under an editor posting `kind` while the action is offered:
    /// what the two actions do, or why posting right away is not possible
    /// now. `None` when it is not offered.
    pub fn hint(self, kind: SingleCommentKind) -> Option<&'static str> {
        match self {
            Self::Absent => None,
            Self::Ready | Self::Posting | Self::Blocked(CommentNowBlock::EmptyText) => {
                Some(kind.both_actions_hint())
            }
            Self::Blocked(CommentNowBlock::PendingReview) => Some(kind.pending_review_hint()),
            Self::Blocked(CommentNowBlock::ReadingConversations) => {
                Some("Posting right away waits until GitHub's conversations are read.")
            }
            Self::Blocked(CommentNowBlock::ConversationsUnreadable) => {
                Some("Posting right away needs GitHub's conversations, which could not be read.")
            }
            Self::Blocked(CommentNowBlock::AnotherPosting) => {
                Some("Another comment is still being posted to GitHub.")
            }
            Self::Blocked(CommentNowBlock::Submitting) => Some("Your review is being submitted."),
            Self::Blocked(CommentNowBlock::CheckingFailedPost) => {
                Some("Checking whether GitHub received it…")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pull_request_detail::review_target::CombinedRange;

    /// A new GitHub comment with text on a single pull request, connected,
    /// conversations read without a pending review, nothing in flight.
    fn ready() -> CommentNowFacts<'static> {
        CommentNowFacts {
            kind: Some(SingleCommentKind::Comment),
            destination: NoteDestination::GitHub,
            target: &ReviewTarget::Layer,
            connection: GitHubConnection::Connected,
            conversations: ConversationsRead::WithoutPendingReview,
            is_empty: false,
            posting: SinglePostActivity::Idle,
            is_submitting: false,
            is_checking_failed_post: false,
        }
    }

    /// New comments and replies to GitHub on a single pull request offer it.
    #[test]
    fn github_comments_and_replies_on_a_pull_request_offer_it() {
        assert_eq!(CommentNow::decide(&ready()), CommentNow::Ready);
        let reply = CommentNowFacts {
            kind: Some(SingleCommentKind::Reply),
            ..ready()
        };
        assert_eq!(CommentNow::decide(&reply), CommentNow::Ready);
    }

    /// Edits, local notes and combined reviews never offer it, whatever else holds.
    #[test]
    fn edits_local_notes_and_combined_reviews_do_not_offer_it() {
        let combined = ReviewTarget::Combined(CombinedRange {
            repo: qd_github::RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            base_sha: "base".into(),
            head_sha: "head".into(),
            first_number: 1,
            last_number: 2,
            first_index: 0,
            last_index: 1,
        });
        for facts in [
            CommentNowFacts {
                kind: None,
                ..ready()
            },
            CommentNowFacts {
                destination: NoteDestination::Local,
                ..ready()
            },
            CommentNowFacts {
                target: &combined,
                ..ready()
            },
            CommentNowFacts {
                target: &ReviewTarget::AwaitingStack,
                ..ready()
            },
            CommentNowFacts {
                kind: None,
                posting: SinglePostActivity::ThisEditor,
                conversations: ConversationsRead::WithPendingReview,
                ..ready()
            },
        ] {
            assert_eq!(CommentNow::decide(&facts), CommentNow::Absent);
            assert!(!CommentNow::decide(&facts).is_offered());
        }
    }

    /// A post of this editor in flight shows Posting; another editor's
    /// blocks it; both win over every other fact.
    #[test]
    fn a_post_in_flight_comes_first() {
        for (posting, expected) in [
            (SinglePostActivity::ThisEditor, CommentNow::Posting),
            (
                SinglePostActivity::AnotherEditor,
                CommentNow::Blocked(CommentNowBlock::AnotherPosting),
            ),
        ] {
            for facts in [
                CommentNowFacts { posting, ..ready() },
                CommentNowFacts {
                    posting,
                    is_empty: true,
                    conversations: ConversationsRead::WithPendingReview,
                    connection: GitHubConnection::Offline,
                    ..ready()
                },
            ] {
                assert_eq!(CommentNow::decide(&facts), expected);
            }
        }
    }

    /// A submission in flight blocks it, then the check after an unclear failure,
    /// before anything the conversations or the text say; a post in flight
    /// still comes first.
    #[test]
    fn a_submission_or_a_check_after_a_failure_blocks_it() {
        let submitting = CommentNowFacts {
            is_submitting: true,
            is_checking_failed_post: true,
            conversations: ConversationsRead::WithPendingReview,
            is_empty: true,
            ..ready()
        };
        assert_eq!(
            CommentNow::decide(&submitting),
            CommentNow::Blocked(CommentNowBlock::Submitting)
        );
        let checking = CommentNowFacts {
            is_checking_failed_post: true,
            conversations: ConversationsRead::WithPendingReview,
            connection: GitHubConnection::Offline,
            ..ready()
        };
        assert_eq!(
            CommentNow::decide(&checking),
            CommentNow::Blocked(CommentNowBlock::CheckingFailedPost)
        );
        for facts in [
            CommentNowFacts {
                is_submitting: true,
                ..ready()
            },
            CommentNowFacts {
                is_checking_failed_post: true,
                ..ready()
            },
        ] {
            assert_ne!(CommentNow::decide(&facts), CommentNow::Ready);
            let posting = CommentNowFacts {
                posting: SinglePostActivity::ThisEditor,
                ..facts
            };
            assert_eq!(CommentNow::decide(&posting), CommentNow::Posting);
            let local = CommentNowFacts {
                destination: NoteDestination::Local,
                ..facts
            };
            assert_eq!(CommentNow::decide(&local), CommentNow::Absent);
        }
        assert_eq!(
            CommentNow::Blocked(CommentNowBlock::CheckingFailedPost).hint(SingleCommentKind::Reply),
            Some("Checking whether GitHub received it…")
        );
    }

    /// A pending review blocks it, connected or not, written or empty.
    #[test]
    fn a_pending_review_blocks_it() {
        for (connection, is_empty) in [
            (GitHubConnection::Connected, false),
            (GitHubConnection::Offline, false),
            (GitHubConnection::Connected, true),
        ] {
            let facts = CommentNowFacts {
                conversations: ConversationsRead::WithPendingReview,
                connection,
                is_empty,
                ..ready()
            };
            assert_eq!(
                CommentNow::decide(&facts),
                CommentNow::Blocked(CommentNowBlock::PendingReview)
            );
        }
    }

    /// An empty text blocks it unless a pending review explains more.
    #[test]
    fn an_empty_text_blocks_it() {
        for conversations in [
            ConversationsRead::Reading,
            ConversationsRead::Unreadable,
            ConversationsRead::WithoutPendingReview,
        ] {
            for connection in [GitHubConnection::Connected, GitHubConnection::Offline] {
                let facts = CommentNowFacts {
                    is_empty: true,
                    conversations,
                    connection,
                    ..ready()
                };
                assert_eq!(
                    CommentNow::decide(&facts),
                    CommentNow::Blocked(CommentNowBlock::EmptyText)
                );
            }
        }
    }

    /// Connected, it waits for the conversations or names their failure;
    /// without a client it is usable, so using it says GitHub is not connected.
    #[test]
    fn unread_conversations_block_it_only_when_connected() {
        for (conversations, connected) in [
            (
                ConversationsRead::Reading,
                CommentNow::Blocked(CommentNowBlock::ReadingConversations),
            ),
            (
                ConversationsRead::Unreadable,
                CommentNow::Blocked(CommentNowBlock::ConversationsUnreadable),
            ),
        ] {
            let facts = CommentNowFacts {
                conversations,
                ..ready()
            };
            assert_eq!(CommentNow::decide(&facts), connected);
            let offline = CommentNowFacts {
                conversations,
                connection: GitHubConnection::Offline,
                ..ready()
            };
            assert_eq!(CommentNow::decide(&offline), CommentNow::Ready);
        }
        let read_offline = CommentNowFacts {
            connection: GitHubConnection::Offline,
            ..ready()
        };
        assert_eq!(CommentNow::decide(&read_offline), CommentNow::Ready);
    }

    /// The hint explains both actions, or why posting now waits, per kind.
    #[test]
    fn hints_explain_the_actions_or_the_block() {
        let comment = SingleCommentKind::Comment;
        let reply = SingleCommentKind::Reply;
        assert_eq!(CommentNow::Absent.hint(comment), None);
        for now in [
            CommentNow::Ready,
            CommentNow::Posting,
            CommentNow::Blocked(CommentNowBlock::EmptyText),
        ] {
            assert_eq!(now.hint(comment), Some(comment.both_actions_hint()));
            assert_eq!(now.hint(reply), Some(reply.both_actions_hint()));
        }
        let pending = CommentNow::Blocked(CommentNowBlock::PendingReview);
        assert!(
            pending
                .hint(comment)
                .unwrap()
                .contains("refuses a comment outside it")
        );
        assert!(
            pending
                .hint(reply)
                .unwrap()
                .contains("single reply would join it")
        );
    }
}
