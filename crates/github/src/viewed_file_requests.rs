use crate::github_client::graphql_error;
use crate::review_queries::IgnoredData;
use crate::viewed_file_queries::{
    MAX_VIEWED_CHANGES_PER_REQUEST, PULL_REQUEST_NODE_ID_QUERY, PullRequestNodeIdData,
    viewed_files_mutation, viewed_files_variables,
};
use crate::{GitHubClient, GitHubError, RepoRef, ViewedFileChange};

impl GitHubClient {
    /// Sets the viewer's viewed mark of each file in `changes` on the pull
    /// request with GraphQL node id `pull_request_node_id`, in one GraphQL
    /// request (one aliased mutation per change, run in order).
    ///
    /// No changes send nothing. More than
    /// [`MAX_VIEWED_CHANGES_PER_REQUEST`] is the caller's mistake (callers
    /// split them into chunks) and is refused with
    /// [`GitHubError::TooManyViewedChanges`] before any request. GitHub
    /// reporting an error for any of the mutations fails the whole call
    /// with [`GitHubError::GraphQl`], although it may have applied the others.
    pub fn set_files_viewed(
        &self,
        pull_request_node_id: &str,
        changes: &[ViewedFileChange],
    ) -> Result<(), GitHubError> {
        // Nothing to set costs no request; too much is refused before sending.
        if changes.is_empty() {
            return Ok(());
        }
        if changes.len() > MAX_VIEWED_CHANGES_PER_REQUEST {
            return Err(GitHubError::TooManyViewedChanges {
                count: changes.len(),
            });
        }

        // One request holding every change; the answer's content is not needed.
        let _: IgnoredData = self.graphql(
            &viewed_files_mutation(changes),
            &viewed_files_variables(pull_request_node_id, changes),
        )?;
        Ok(())
    }

    /// The GraphQL node id of pull request `number` in `repo`, which
    /// mutations on it name. One GraphQL request.
    pub fn pull_request_node_id(&self, repo: &RepoRef, number: u64) -> Result<String, GitHubError> {
        let data: PullRequestNodeIdData = self.graphql(
            PULL_REQUEST_NODE_ID_QUERY,
            &serde_json::json!({ "owner": repo.owner, "name": repo.name, "number": number }),
        )?;
        data.into_node_id().ok_or_else(|| {
            graphql_error(format!(
                "GitHub found no pull request #{number} in {}",
                repo.full_name()
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewedMark;

    fn changes(count: usize) -> Vec<ViewedFileChange> {
        (0..count)
            .map(|index| ViewedFileChange {
                path: format!("file{index}.rs"),
                mark: ViewedMark::Viewed,
            })
            .collect()
    }

    /// No changes and too many changes both return before any request is sent.
    #[test]
    fn empty_and_oversized_batches_send_nothing() {
        let client = GitHubClient::new("unused");
        client.set_files_viewed("PR_1", &[]).unwrap();
        let oversized =
            client.set_files_viewed("PR_1", &changes(MAX_VIEWED_CHANGES_PER_REQUEST + 1));
        assert!(matches!(
            oversized,
            Err(GitHubError::TooManyViewedChanges { count }) if count == MAX_VIEWED_CHANGES_PER_REQUEST + 1
        ));
        assert_eq!(client.usage().snapshot().requests, 0);
    }
}
