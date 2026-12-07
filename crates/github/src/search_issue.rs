use serde::Deserialize;

use crate::{Label, PullRequest, PullRequestState, RepoRef, User};

/// An issue's `state` once it is closed (a merged pull request is closed too).
const CLOSED_STATE: &str = "closed";

/// An issue or pull request as `GET /search/issues`, `GET /repos/{o}/{r}/issues`
/// and `GET /repos/{o}/{r}/issues/{n}` return it: issue-shaped, with the
/// repository only as an API URL. A pull request carries a `pull_request`
/// object (with `merged_at` once merged); a plain issue has none.
#[derive(Deserialize)]
pub(crate) struct SearchIssue {
    pub id: u64,
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub user: User,
    pub html_url: String,
    pub repository_url: String,
    #[serde(default)]
    pub draft: bool,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub labels: Vec<Label>,
    /// `open` or `closed`; missing reads as open.
    #[serde(default)]
    state: Option<String>,
    /// Present only on pull requests.
    #[serde(default)]
    pull_request: Option<IssuePullRequest>,
}

/// The `pull_request` object of an issue-shaped pull request.
#[derive(Deserialize)]
struct IssuePullRequest {
    /// When it was merged; `null` while open or closed unmerged.
    #[serde(default)]
    merged_at: Option<String>,
}

impl SearchIssue {
    /// Whether this item is a pull request rather than a plain issue.
    pub fn is_pull_request(&self) -> bool {
        self.pull_request.is_some()
    }

    /// Whether it is open: a merged or closed one is not.
    pub fn is_open(&self) -> bool {
        self.pull_request_state() == PullRequestState::Open
    }

    /// Open, closed or merged: merged once `merged_at` is set, closed when
    /// `state` says so, open otherwise.
    fn pull_request_state(&self) -> PullRequestState {
        let is_merged = self
            .pull_request
            .as_ref()
            .is_some_and(|pull_request| pull_request.merged_at.is_some());
        let is_closed = self.state.as_deref() == Some(CLOSED_STATE);
        match (is_merged, is_closed) {
            (true, _) => PullRequestState::Merged,
            (false, true) => PullRequestState::Closed,
            (false, false) => PullRequestState::Open,
        }
    }

    /// Converts to a [`PullRequest`]; `None` when the repository URL is malformed.
    pub fn into_pull_request(self) -> Option<PullRequest> {
        let state = self.pull_request_state();
        Some(PullRequest {
            id: self.id,
            number: self.number,
            repo: RepoRef::from_api_url(&self.repository_url)?,
            title: self.title,
            body: self.body,
            author: self.user,
            html_url: self.html_url,
            draft: self.draft,
            state,
            created_at: self.created_at,
            updated_at: self.updated_at,
            labels: self.labels,
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An issue-shaped item of `number` with `state` and the given
    /// `pull_request` JSON (`None`: a plain issue).
    fn item(state: &str, pull_request: Option<&str>) -> SearchIssue {
        let pull_request = pull_request
            .map(|object| format!(r#", "pull_request": {object}"#))
            .unwrap_or_default();
        let json = format!(
            r#"{{
                "id": 7, "number": 12, "title": "Widgets", "body": null, "state": "{state}",
                "user": {{"login": "octo", "avatar_url": "https://x"}},
                "html_url": "https://github.com/octo/widgets/pull/12",
                "repository_url": "https://api.github.com/repos/octo/widgets",
                "labels": [],
                "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z"
                {pull_request}
            }}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    /// A search result maps to a pull request with its repository parsed from the URL.
    #[test]
    fn search_issue_maps_to_pull_request() {
        let json = r#"{
            "id": 1, "number": 42, "title": "Fix it", "body": null,
            "user": {"login": "octo", "avatar_url": "https://x"},
            "html_url": "https://github.com/a/b/pull/42",
            "repository_url": "https://api.github.com/repos/a/b",
            "draft": true,
            "labels": [{"id": 1, "name": "bug", "color": "d73a4a", "default": true}],
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z"
        }"#;
        let issue: SearchIssue = serde_json::from_str(json).unwrap();
        let pull_request = issue.into_pull_request().unwrap();
        assert_eq!(pull_request.repo.full_name(), "a/b");
        assert_eq!(pull_request.number, 42);
        assert!(pull_request.draft);
        assert_eq!(pull_request.labels[0].name, "bug");
        assert_eq!(pull_request.state, PullRequestState::Open);
    }

    /// An open pull request reads as open.
    #[test]
    fn open_pull_request_is_open() {
        let open = item(
            "open",
            Some(
                r#"{"url": "https://api.github.com/repos/octo/widgets/pulls/12", "merged_at": null}"#,
            ),
        );
        assert!(open.is_pull_request() && open.is_open());
        assert_eq!(
            open.into_pull_request().unwrap().state,
            PullRequestState::Open
        );
    }

    /// A pull request closed without merging reads as closed.
    #[test]
    fn closed_pull_request_is_closed() {
        let closed = item("closed", Some(r#"{"merged_at": null}"#));
        assert!(closed.is_pull_request() && !closed.is_open());
        assert_eq!(
            closed.into_pull_request().unwrap().state,
            PullRequestState::Closed
        );
    }

    /// A merged pull request (closed, with `merged_at`) reads as merged.
    #[test]
    fn merged_pull_request_is_merged() {
        let merged = item("closed", Some(r#"{"merged_at": "2026-01-03T00:00:00Z"}"#));
        assert!(merged.is_pull_request() && !merged.is_open());
        assert_eq!(
            merged.into_pull_request().unwrap().state,
            PullRequestState::Merged
        );
    }

    /// A plain issue has no `pull_request` object, so it is no pull request.
    #[test]
    fn plain_issue_is_no_pull_request() {
        assert!(!item("open", None).is_pull_request());
    }
}
