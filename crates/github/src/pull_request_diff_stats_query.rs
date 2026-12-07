use std::collections::HashMap;

use serde::Deserialize;

use crate::aliased_pull_requests_query::{AliasedPullRequestsData, AliasedPullRequestsQuery};
use crate::{GitHubClient, GitHubError, PullRequestDiffStats, RepoRef};

/// Gateway timeout statuses GitHub GraphQL returns when computing diff stats
/// for too many large pull requests in one request.
const BAD_GATEWAY: u16 = 502;
const GATEWAY_TIMEOUT: u16 = 504;

/// The lookup of pull requests' diff size summary (`additions`, `deletions`,
/// `changedFiles`), kept separate from branch/stack lookup because computing
/// diff stats in large repositories can hit GitHub's GraphQL gateway timeout.
const DIFF_STATS_QUERY: AliasedPullRequestsQuery = AliasedPullRequestsQuery {
    operation: "PullRequestDiffStats",
    alias_prefix: "pr",
    selection: "number additions deletions changedFiles",
};

/// The data of a [`pull_request_diff_stats_query`].
#[derive(Deserialize)]
#[serde(transparent)]
struct PullRequestDiffStatsData {
    found: AliasedPullRequestsData<DiffStatsNode>,
}

/// One looked-up pull request's diff summary.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiffStatsNode {
    number: u64,
    additions: u64,
    deletions: u64,
    changed_files: u64,
}

impl PullRequestDiffStatsData {
    fn into_stats(self) -> HashMap<u64, PullRequestDiffStats> {
        self.found
            .into_pull_requests()
            .map(|node| {
                (
                    node.number,
                    PullRequestDiffStats {
                        additions: node.additions,
                        deletions: node.deletions,
                        changed_files: node.changed_files,
                    },
                )
            })
            .collect()
    }
}

fn pull_request_diff_stats_query(numbers: &[u64]) -> String {
    DIFF_STATS_QUERY.text(numbers)
}

fn is_gateway_timeout(error: &GitHubError) -> bool {
    matches!(
        error,
        GitHubError::Api {
            status: BAD_GATEWAY | GATEWAY_TIMEOUT,
            ..
        }
    )
}

/// Runs `fetch` on `numbers`; when GitHub answers 502/504 (gateway timeout),
/// halves the slice and retries each half so one expensive pull request never
/// starves the rest of the batch (a lone timed-out pull request is skipped).
fn fetch_with_adaptive_split(
    numbers: &[u64],
    fetch: &mut impl FnMut(&[u64]) -> Result<HashMap<u64, PullRequestDiffStats>, GitHubError>,
) -> Result<HashMap<u64, PullRequestDiffStats>, GitHubError> {
    if numbers.is_empty() {
        return Ok(HashMap::new());
    }
    match fetch(numbers) {
        Ok(found) => Ok(found),
        Err(error) if is_gateway_timeout(&error) => {
            if numbers.len() == 1 {
                return Ok(HashMap::new());
            }
            let mid = numbers.len() / 2;
            let mut found = fetch_with_adaptive_split(&numbers[..mid], fetch)?;
            found.extend(fetch_with_adaptive_split(&numbers[mid..], fetch)?);
            Ok(found)
        }
        Err(error) => Err(error),
    }
}

impl GitHubClient {
    /// Looks up `additions`, `deletions` and `changedFiles` for `numbers` of
    /// `repo` in one GraphQL request, automatically splitting the batch when
    /// GitHub's GraphQL gateway times out (502/504).
    pub fn pull_request_diff_stats(
        &self,
        repo: &RepoRef,
        numbers: &[u64],
    ) -> Result<HashMap<u64, PullRequestDiffStats>, GitHubError> {
        let variables = serde_json::json!({ "owner": repo.owner, "name": repo.name });
        fetch_with_adaptive_split(numbers, &mut |batch| {
            let data: PullRequestDiffStatsData =
                self.graphql(&pull_request_diff_stats_query(batch), &variables)?;
            Ok(data.into_stats())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphql_response::GraphQlResponse;

    #[test]
    fn writes_aliased_diff_stats_query() {
        assert_eq!(
            pull_request_diff_stats_query(&[7, 12]),
            "query PullRequestDiffStats($owner: String!, $name: String!) {\n  repository(owner: $owner, name: $name) {\n    pr7: pullRequest(number: 7) { number additions deletions changedFiles }\n    pr12: pullRequest(number: 12) { number additions deletions changedFiles }\n  }\n}\n"
        );
    }

    #[test]
    fn decodes_diff_stats_and_skips_null_entries() {
        let json = r#"{"data": {"repository": {
            "pr7": {"number": 7, "additions": 42, "deletions": 7, "changedFiles": 3},
            "pr8": null
        }}}"#;
        let response: GraphQlResponse<PullRequestDiffStatsData> =
            serde_json::from_str(json).unwrap();
        let found = response.into_data().unwrap().into_stats();
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[&7],
            PullRequestDiffStats {
                additions: 42,
                deletions: 7,
                changed_files: 3,
            }
        );
    }

    #[test]
    fn splits_batches_on_gateway_timeout_and_skips_lone_slow_pr() {
        let mut attempts: Vec<Vec<u64>> = Vec::new();
        let found = fetch_with_adaptive_split(&[1, 2, 3, 4], &mut |batch| {
            attempts.push(batch.to_vec());
            if batch.contains(&3) {
                return Err(GitHubError::Api {
                    status: 502,
                    body: String::new(),
                });
            }
            Ok(batch
                .iter()
                .map(|&n| {
                    (
                        n,
                        PullRequestDiffStats {
                            additions: n * 10,
                            deletions: n,
                            changed_files: 1,
                        },
                    )
                })
                .collect())
        })
        .unwrap();

        assert_eq!(found.len(), 3);
        assert!(found.contains_key(&1));
        assert!(found.contains_key(&2));
        assert!(!found.contains_key(&3));
        assert!(found.contains_key(&4));
        assert_eq!(attempts, vec![vec![1, 2, 3, 4], vec![1, 2], vec![3, 4], vec![3], vec![4]]);
    }
}
