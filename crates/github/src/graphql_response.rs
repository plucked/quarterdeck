use serde::Deserialize;

use crate::{GitHubError, GraphQlDataShape, GraphQlProblem};

/// The `type` GitHub gives an error on data the token may not read.
const FORBIDDEN_ERROR_TYPE: &str = "FORBIDDEN";
/// The `type` GitHub gives an error when the GraphQL budget is used up; the
/// answer still comes with status 200.
const RATE_LIMITED_ERROR_TYPE: &str = "RATE_LIMITED";

/// A GraphQL answer: the data, or (with status 200 all the same) errors.
#[derive(Deserialize)]
pub(crate) struct GraphQlResponse<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphQlError>,
    /// What `data` held, read from the answer's text by [`Self::parse`]
    /// when it came with errors or without data.
    #[serde(skip, default = "not_read")]
    data_shape: GraphQlDataShape,
}

#[derive(Deserialize)]
struct GraphQlError {
    message: String,
    /// GitHub's kind of error (`FORBIDDEN`, `NOT_FOUND`, …), when it says.
    #[serde(rename = "type", default)]
    kind: Option<String>,
    /// Where in the answer it sits (field names and list indexes), when it says.
    #[serde(default)]
    path: Vec<serde_json::Value>,
}

/// Only an answer's `data`, as it came, to see what a failed one held.
#[derive(Deserialize)]
struct RawData {
    #[serde(default)]
    data: Option<serde_json::Value>,
}

/// The data shape of an answer built without its text.
fn not_read() -> GraphQlDataShape {
    GraphQlDataShape::NotRead
}

impl<T: serde::de::DeserializeOwned> GraphQlResponse<T> {
    /// The answer in `body`; when it came with errors or without data, the
    /// text is read a second time for what its `data` held (the typed data
    /// keeps only what callers use).
    pub fn parse(body: &str) -> Result<Self, serde_json::Error> {
        let mut answer: Self = serde_json::from_str(body)?;
        if answer.data.is_none() || !answer.errors.is_empty() {
            let raw: RawData = serde_json::from_str(body)?;
            answer.data_shape = GraphQlDataShape::of(raw.data.as_ref());
        }
        Ok(answer)
    }
}

impl<T> GraphQlResponse<T> {
    /// Whether GitHub refused the query because the budget is used up: any
    /// error of type `RATE_LIMITED`.
    pub fn is_rate_limited(&self) -> bool {
        self.errors
            .iter()
            .any(|error| error.kind.as_deref() == Some(RATE_LIMITED_ERROR_TYPE))
    }

    /// The data, or, when there is none (or when GraphQL reported errors
    /// next to partial data, which callers do not use),
    /// [`GitHubError::GraphQl`] with the errors' messages joined, their
    /// types and depths, and what the data held.
    pub fn into_data(self) -> Result<T, GitHubError> {
        if let (Some(data), true) = (self.data, self.errors.is_empty()) {
            return Ok(data);
        }
        let problems = self
            .errors
            .iter()
            .map(|error| GraphQlProblem {
                kind: error.kind.clone(),
                depth: error.path.len(),
            })
            .collect();
        let message = if self.errors.is_empty() {
            "GitHub sent no data".to_owned()
        } else {
            let messages: Vec<String> =
                self.errors.into_iter().map(|error| error.message).collect();
            messages.join("; ")
        };
        Err(GitHubError::GraphQl {
            message,
            problems,
            data: self.data_shape,
        })
    }

    /// The data, also when GitHub withheld parts of it (as `null`) because
    /// the token may not read them (every error `FORBIDDEN`); any other
    /// error, or no data, fails as in [`GraphQlResponse::into_data`].
    pub fn into_data_or_forbidden(self) -> Result<T, GitHubError> {
        let is_only_forbidden = !self.errors.is_empty()
            && self
                .errors
                .iter()
                .all(|error| error.kind.as_deref() == Some(FORBIDDEN_ERROR_TYPE));
        match (is_only_forbidden, self.data) {
            (true, Some(data)) => Ok(data),
            (_, data) => Self {
                data,
                errors: self.errors,
                data_shape: self.data_shape,
            }
            .into_data(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `json`, a GraphQL answer, fails with.
    fn failure_of(json: &str) -> GitHubError {
        GraphQlResponse::<serde_json::Value>::parse(json)
            .unwrap()
            .into_data()
            .unwrap_err()
    }

    /// One problem of `kind` at `depth`.
    fn problem(kind: Option<&str>, depth: usize) -> GraphQlProblem {
        GraphQlProblem {
            kind: kind.map(str::to_owned),
            depth,
        }
    }

    /// The errors' types and depths travel with the failure, in order, with
    /// what the data held; the text shown is the joined messages as before.
    #[test]
    fn failures_keep_types_depths_and_data() {
        let cases: [(&str, &str, Vec<GraphQlProblem>, GraphQlDataShape); 7] = [
            // A refusal of the whole request.
            (
                r#"{"data": null, "errors": [{"type": "UNPROCESSABLE", "message": "One pending review per pull request"}]}"#,
                "One pending review per pull request",
                vec![problem(Some("UNPROCESSABLE"), 0)],
                GraphQlDataShape::Absent,
            ),
            // A refusal at the mutation field, which is null.
            (
                r#"{"data": {"addPullRequestReview": null}, "errors": [{"type": "UNPROCESSABLE", "path": ["addPullRequestReview"], "message": "no"}]}"#,
                "no",
                vec![problem(Some("UNPROCESSABLE"), 1)],
                GraphQlDataShape::AllFieldsNull,
            ),
            // The mutation ran; a field of its payload was refused.
            (
                r#"{"data": {"addPullRequestReview": {"pullRequestReview": null}}, "errors": [{"type": "FORBIDDEN", "path": ["addPullRequestReview", "pullRequestReview"], "message": "denied"}]}"#,
                "denied",
                vec![problem(Some("FORBIDDEN"), 2)],
                GraphQlDataShape::SomeFields,
            ),
            // An allowlisted type without a path, next to data that came back.
            (
                r#"{"data": {"addPullRequestReview": {"pullRequestReview": {"id": "R_1"}}}, "errors": [{"type": "FORBIDDEN", "message": "denied"}]}"#,
                "denied",
                vec![problem(Some("FORBIDDEN"), 0)],
                GraphQlDataShape::SomeFields,
            ),
            // GitHub's answer to a request that ran too long: no type.
            (
                r#"{"data": null, "errors": [{"message": "Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug."}]}"#,
                "Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug.",
                vec![problem(None, 0)],
                GraphQlDataShape::Absent,
            ),
            // Neither data nor errors.
            (
                r#"{"data": null}"#,
                "GitHub sent no data",
                vec![],
                GraphQlDataShape::Absent,
            ),
            // Two errors, one of a type not known as a refusal.
            (
                r#"{"errors": [{"type": "NOT_FOUND", "message": "a"}, {"type": "SOMETHING_NEW", "message": "b"}]}"#,
                "a; b",
                vec![
                    problem(Some("NOT_FOUND"), 0),
                    problem(Some("SOMETHING_NEW"), 0),
                ],
                GraphQlDataShape::Absent,
            ),
        ];
        for (json, expected_message, expected_problems, expected_data) in cases {
            let failure = failure_of(json);
            assert_eq!(
                failure.to_string(),
                format!("GitHub API returned 200: {expected_message}")
            );
            let GitHubError::GraphQl {
                message,
                problems,
                data,
            } = failure
            else {
                panic!("{json} did not fail as GraphQL");
            };
            assert_eq!(message, expected_message);
            assert_eq!(problems, expected_problems, "{json}");
            assert_eq!(data, expected_data, "{json}");
        }
    }

    /// An answer built without its text says its data was not looked at.
    #[test]
    fn an_answer_built_without_its_text_did_not_read_its_data() {
        let answer: GraphQlResponse<serde_json::Value> =
            serde_json::from_str(r#"{"data": null}"#).unwrap();
        assert!(matches!(
            answer.into_data(),
            Err(GitHubError::GraphQl {
                data: GraphQlDataShape::NotRead,
                ..
            })
        ));
    }
}
