//! The GraphQL texts that set files' viewed marks and look up a pull
//! request's node id, and their answers.

use std::fmt::Write as _;

use serde::Deserialize;

use crate::ViewedFileChange;

/// The most viewed marks one request sets: one aliased mutation each. Kept
/// well below GitHub's per-request limits, so a bulk action of hundreds of
/// files costs a handful of requests.
pub const MAX_VIEWED_CHANGES_PER_REQUEST: usize = 50;

/// A pull request's GraphQL node id by repository and number. One GraphQL
/// request (1 point).
pub(crate) const PULL_REQUEST_NODE_ID_QUERY: &str = r"
query PullRequestNodeId($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) { id } }
}
";

/// The mutation text setting each of `changes` in order: the pull request
/// as `$pr`, each path as its own variable `$p<i>` (never written into the
/// text, so no path can change the query), and one aliased field `m<i>`
/// per change, `markFileAsViewed` or `unmarkFileAsViewed` by its mark.
/// GitHub runs a mutation's fields one after another in this order.
pub(crate) fn viewed_files_mutation(changes: &[ViewedFileChange]) -> String {
    // Declare the pull request and one path variable per change.
    let mut text = String::from("mutation SetFilesViewed($pr: ID!");
    for index in 0..changes.len() {
        write!(text, ", $p{index}: String!").expect("writing to a String cannot fail");
    }
    text.push_str(") {\n");

    // One aliased mutation per change, in the order given.
    for (index, change) in changes.iter().enumerate() {
        writeln!(
            text,
            "  m{index}: {}(input: {{pullRequestId: $pr, path: $p{index}}}) {{ clientMutationId }}",
            change.mark.mutation_field()
        )
        .expect("writing to a String cannot fail");
    }
    text.push('}');
    text
}

/// The variables of [`viewed_files_mutation`]: `pr` and each `p<i>`.
pub(crate) fn viewed_files_variables(
    pull_request_node_id: &str,
    changes: &[ViewedFileChange],
) -> serde_json::Value {
    let mut variables = serde_json::Map::new();
    variables.insert("pr".to_owned(), pull_request_node_id.into());
    for (index, change) in changes.iter().enumerate() {
        variables.insert(format!("p{index}"), change.path.as_str().into());
    }
    serde_json::Value::Object(variables)
}

/// The data of [`PULL_REQUEST_NODE_ID_QUERY`].
#[derive(Deserialize)]
pub(crate) struct PullRequestNodeIdData {
    repository: Option<RepositoryNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepositoryNode {
    pull_request: Option<PullRequestNode>,
}

#[derive(Deserialize)]
struct PullRequestNode {
    id: String,
}

impl PullRequestNodeIdData {
    /// The node id, when the repository and pull request were found.
    pub fn into_node_id(self) -> Option<String> {
        Some(self.repository?.pull_request?.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewedMark;
    use crate::graphql_response::GraphQlResponse;

    fn change(path: &str, mark: ViewedMark) -> ViewedFileChange {
        ViewedFileChange {
            path: path.to_owned(),
            mark,
        }
    }

    /// Each change gets its own alias and path variable, both mutation kinds
    /// appear by mark, and the order given is kept.
    #[test]
    fn builds_aliased_mutations_in_order() {
        let changes = [
            change("src/a.rs", ViewedMark::Viewed),
            change("b.rs", ViewedMark::Unviewed),
            change("c.rs", ViewedMark::Viewed),
        ];
        let text = viewed_files_mutation(&changes);
        assert_eq!(
            text,
            "mutation SetFilesViewed($pr: ID!, $p0: String!, $p1: String!, $p2: String!) {\n\
             \x20 m0: markFileAsViewed(input: {pullRequestId: $pr, path: $p0}) { clientMutationId }\n\
             \x20 m1: unmarkFileAsViewed(input: {pullRequestId: $pr, path: $p1}) { clientMutationId }\n\
             \x20 m2: markFileAsViewed(input: {pullRequestId: $pr, path: $p2}) { clientMutationId }\n\
             }"
        );
    }

    /// Paths travel only as variables, so quotes or braces in a name never
    /// reach the query text.
    #[test]
    fn keeps_paths_out_of_the_text() {
        let changes = [change(r#"odd"} { name.rs"#, ViewedMark::Viewed)];
        let text = viewed_files_mutation(&changes);
        assert!(!text.contains("odd"));
        let variables = viewed_files_variables("PR_1", &changes);
        assert_eq!(
            variables,
            serde_json::json!({"pr": "PR_1", "p0": r#"odd"} { name.rs"#})
        );
    }

    /// The answer's node id is read; a missing pull request or repository gives none.
    #[test]
    fn reads_the_node_id() {
        let json = r#"{"data": {"repository": {"pullRequest": {"id": "PR_kw1"}}}}"#;
        let answer: GraphQlResponse<PullRequestNodeIdData> = serde_json::from_str(json).unwrap();
        assert_eq!(
            answer.into_data().unwrap().into_node_id().as_deref(),
            Some("PR_kw1")
        );

        for json in [
            r#"{"data": {"repository": {"pullRequest": null}}}"#,
            r#"{"data": {"repository": null}}"#,
        ] {
            let answer: GraphQlResponse<PullRequestNodeIdData> =
                serde_json::from_str(json).unwrap();
            assert_eq!(answer.into_data().unwrap().into_node_id(), None);
        }
    }
}
