use qd_github::{GitHubClient, GitHubError, ViewedFileChange};

use super::marked_pull_request::MarkedPullRequest;
use super::send_outcome::SendOutcome;

/// One pull request's chunk of viewed marks, sent in one request: at most
/// `MAX_VIEWED_CHANGES_PER_REQUEST` files, each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewedMarkBatch {
    pub pull_request: MarkedPullRequest,
    /// The pull request's GraphQL node id, when known; a send looks it up
    /// otherwise and keeps it here.
    pub node_id: Option<String>,
    pub changes: Vec<ViewedFileChange>,
}

impl ViewedMarkBatch {
    /// Sends the chunk: looks up the node id when not known (one request),
    /// then sets every mark (one request). Blocking: runs on the background
    /// executor. Hands the batch back with what happened, for the queue.
    pub fn send(mut self, client: &GitHubClient) -> (Self, SendOutcome) {
        let result = self
            .resolve_node_id(client)
            .and_then(|node_id| client.set_files_viewed(&node_id, &self.changes));
        (self, SendOutcome::of(result))
    }

    /// The node id: the known one, else looked up and remembered.
    fn resolve_node_id(&mut self, client: &GitHubClient) -> Result<String, GitHubError> {
        if let Some(node_id) = &self.node_id {
            return Ok(node_id.clone());
        }
        let node_id =
            client.pull_request_node_id(&self.pull_request.repo, self.pull_request.number)?;
        self.node_id = Some(node_id.clone());
        Ok(node_id)
    }
}
