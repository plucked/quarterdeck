use qd_github::{GitHubClient, ThreadLines};

use super::single_post_failure::SinglePostFailure;

/// One comment posted to GitHub right away, outside the reader's drafted
/// review: what is sent, worked out on the main thread before the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SingleComment {
    /// A new conversation, as a review of its own (event `COMMENT`, empty
    /// body) on pull request `pull_request_node_id`, pinned to `head_sha`.
    Thread {
        pull_request_node_id: String,
        head_sha: String,
        path: String,
        lines: ThreadLines,
        body: String,
    },
    /// A reply to conversation `thread_id` of pull request
    /// `pull_request_node_id`, outside any review.
    Reply {
        pull_request_node_id: String,
        thread_id: String,
        body: String,
    },
}

impl SingleComment {
    /// Sends it: one GraphQL request for a new conversation (GitHub refuses
    /// it itself while the viewer has a pending review); for a reply first
    /// one reading whether the viewer has a pending review now, since GitHub
    /// would put the reply into it, and the reply only when there is none.
    /// Each request is given up after 30 s.
    ///
    /// Blocking: runs on the background executor.
    pub fn post(&self, client: &GitHubClient) -> Result<(), SinglePostFailure> {
        match self {
            Self::Thread {
                pull_request_node_id,
                head_sha,
                path,
                lines,
                body,
            } => Ok(client.add_single_comment(
                pull_request_node_id,
                head_sha,
                path,
                *lines,
                body,
            )?),
            Self::Reply {
                pull_request_node_id,
                thread_id,
                body,
            } => {
                // Nothing is sent until this read answers, so its failure is a refusal.
                let has_pending_review = client
                    .has_pending_review(pull_request_node_id)
                    .map_err(|error| SinglePostFailure::unsent_after_pending_review_read(&error))?;
                if has_pending_review {
                    return Err(SinglePostFailure::PendingReview);
                }
                Ok(client.add_single_reply(thread_id, body)?)
            }
        }
    }
}
