use qd_github::{GitHubClient, RepoRef, ThreadLines};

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
    /// A comment on the whole of file `path` of pull request `number` in
    /// `repo` (node id `pull_request_node_id`), pinned to `head_sha`, posted
    /// through REST: what a comment on lines beyond the patch becomes, its
    /// `body` led by the link to them.
    FileComment {
        pull_request_node_id: String,
        repo: RepoRef,
        number: u64,
        head_sha: String,
        path: String,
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
    /// it itself while the viewer has a pending review); one REST request
    /// for a reply and for a comment on a file first one reading whether
    /// the viewer has a pending review now, since GitHub would put the reply
    /// into it, and the comment only when there is none: one REST request
    /// for a comment on a file, one GraphQL request for a reply. Each
    /// request is given up after 30 s.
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
            Self::FileComment {
                pull_request_node_id,
                repo,
                number,
                head_sha,
                path,
                body,
            } => {
                refuse_while_pending(client, pull_request_node_id)?;
                Ok(client.add_single_file_comment(repo, *number, head_sha, path, body)?)
            }
            Self::Reply {
                pull_request_node_id,
                thread_id,
                body,
            } => {
                refuse_while_pending(client, pull_request_node_id)?;
                Ok(client.add_single_reply(thread_id, body)?)
            }
        }
    }
}

/// Reads whether the viewer has a pending review on pull request
/// `pull_request_node_id` now, and refuses to go on while there is one.
/// Nothing is sent until this read answers, so its failure is a refusal.
fn refuse_while_pending(
    client: &GitHubClient,
    pull_request_node_id: &str,
) -> Result<(), SinglePostFailure> {
    let has_pending_review = client
        .has_pending_review(pull_request_node_id)
        .map_err(|error| SinglePostFailure::unsent_after_pending_review_read(&error))?;
    if has_pending_review {
        return Err(SinglePostFailure::PendingReview);
    }
    Ok(())
}
