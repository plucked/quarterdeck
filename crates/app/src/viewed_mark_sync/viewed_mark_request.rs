use qd_github::{GitHubClient, ViewedFileChange};

use super::marked_pull_request::MarkedPullRequest;

/// The viewed marks one action set on one pull request (a single checkbox,
/// or every file of a folder, Reset, a guide item or bucket, an Undo), to
/// send to GitHub, as the detail view hands them over.
pub struct ViewedMarkRequest {
    pub client: GitHubClient,
    pub pull_request: MarkedPullRequest,
    /// The pull request's GraphQL node id, when the view already has it.
    pub node_id: Option<String>,
    pub changes: Vec<ViewedFileChange>,
}
