use std::time::Duration;

use crate::github_client::JSON_MEDIA_TYPE;
use crate::github_client::graphql_error;
use crate::review_queries::{
    ADD_REPLY_MUTATION, ADD_REVIEW_MUTATION, DELETE_COMMENT_MUTATION, DELETE_REVIEW_MUTATION,
    IgnoredData, PENDING_REVIEW_QUERY, PendingReviewData, RESOLVE_THREAD_MUTATION,
    REVIEW_STATE_QUERY, ReviewStateData, UNRESOLVE_THREAD_MUTATION, UPDATE_COMMENT_MUTATION,
};
use crate::review_submitting::{draft_thread, reply_variables, submit_review_with};
use crate::{
    GitHubClient, GitHubError, PullRequestReviewState, RepoRef, ReviewEvent, ReviewSubmission,
    SubmittedPart, ThreadLines,
};

/// How long one request the reader waits on may take before it is given up,
/// so a hung connection cannot hold them for good: each request of the
/// conversations read (`review_state`, every page) and of a single comment
/// (the comment or reply, and the pending-review read before a reply).
const INTERACTIVE_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

impl GitHubClient {
    /// The review state of a pull request: its conversations, the viewer
    /// and the viewer's pending review. Additional pages are read for long
    /// conversations and large reviews; each request is given up after 30 s.
    pub fn review_state(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Result<PullRequestReviewState, GitHubError> {
        collect_review_pages(|cursor| {
            let mut data: ReviewStateData = self.graphql_within(
                REVIEW_STATE_QUERY,
                &serde_json::json!({
                    "owner":repo.owner, "name":repo.name, "number":number,"cursor":cursor
                }),
                INTERACTIVE_REQUEST_TIMEOUT,
            )?;
            let next = data.complete_comments(|thread, after| {
                self.graphql_within(
                    crate::review_queries::THREAD_COMMENTS_QUERY,
                    &serde_json::json!({"thread":thread,"cursor":after}),
                    INTERACTIVE_REQUEST_TIMEOUT,
                )
            })?;
            Ok((data.into_state().map_err(graphql_error)?, next))
        })
    }

    /// Submits `submission` as the viewer's review. Without replies or a
    /// pending review it is one request; otherwise the threads and replies
    /// go into the pending review (created first when there is none) one by
    /// one, reported through `on_submitted` as GitHub takes them, then the
    /// review is submitted.
    pub fn submit_review(
        &self,
        state: &PullRequestReviewState,
        submission: &ReviewSubmission,
        on_submitted: &mut dyn FnMut(SubmittedPart),
    ) -> Result<(), GitHubError> {
        submit_review_with(self, state, submission, on_submitted)
    }

    /// Posts one new conversation on `lines` of `path` on its own, as
    /// GitHub's "Add single comment" does: one request creating and
    /// submitting a review of event `COMMENT` with an empty body that holds
    /// only that conversation, pinned to `head_sha`, the displayed head.
    /// Nothing else of the viewer's goes with it. GitHub refuses it while
    /// the viewer has a pending review. An answer without GraphQL errors
    /// means GitHub took it. Given up after 30 s; then GitHub may or may not
    /// have taken it.
    pub fn add_single_comment(
        &self,
        pull_request_node_id: &str,
        head_sha: &str,
        path: &str,
        lines: ThreadLines,
        body: &str,
    ) -> Result<(), GitHubError> {
        let variables = single_comment_variables(pull_request_node_id, head_sha, path, lines, body);
        let _: IgnoredData =
            self.graphql_within(ADD_REVIEW_MUTATION, &variables, INTERACTIVE_REQUEST_TIMEOUT)?;
        Ok(())
    }

    /// Posts one comment on the whole of file `path` of pull request
    /// `number` at once, pinned to `head_sha`, the displayed head: REST's
    /// review comment with `subject_type: file` (GraphQL's batch takes no
    /// file conversation, and a lone one needs a pending review). GitHub
    /// shows it at once as a `COMMENTED` review of its own. One request
    /// (API version 2022-11-28), given up after 30 s; then GitHub may or may
    /// not have taken it. A refusal is [`GitHubError::Api`] with its 4xx
    /// status (422 for what it cannot place).
    pub fn add_single_file_comment(
        &self,
        repo: &RepoRef,
        number: u64,
        head_sha: &str,
        path: &str,
        body: &str,
    ) -> Result<(), GitHubError> {
        let request = FileCommentRequest::new(repo, number, head_sha, path, body);
        let post = self
            .agent()
            .post(&request.url)
            .config()
            .timeout_global(Some(INTERACTIVE_REQUEST_TIMEOUT))
            .build();
        let builder = self.with_headers(post, JSON_MEDIA_TYPE, None);
        self.read_response(builder.send_json(&request.body)?, &mut |_| {})?;
        Ok(())
    }

    /// Posts one reply to conversation `thread_id` at once, outside any
    /// review (the reply request without a review id). While the viewer has
    /// a pending review on GitHub, GitHub adds the reply to that review
    /// instead, where only the viewer sees it until the review is submitted,
    /// so callers ask [`Self::has_pending_review`] first. Given up after 30 s;
    /// then GitHub may or may not have taken it.
    pub fn add_single_reply(&self, thread_id: &str, body: &str) -> Result<(), GitHubError> {
        let _: IgnoredData = self.graphql_within(
            ADD_REPLY_MUTATION,
            &reply_variables(None, thread_id, body),
            INTERACTIVE_REQUEST_TIMEOUT,
        )?;
        Ok(())
    }

    /// Whether the viewer has a pending review on pull request
    /// `pull_request_node_id` now: one GraphQL request, given up after 30 s.
    pub fn has_pending_review(&self, pull_request_node_id: &str) -> Result<bool, GitHubError> {
        let data: PendingReviewData = self.graphql_within(
            PENDING_REVIEW_QUERY,
            &serde_json::json!({ "pullRequestId": pull_request_node_id }),
            INTERACTIVE_REQUEST_TIMEOUT,
        )?;
        data.has_pending_review().map_err(graphql_error)
    }

    /// Discards the viewer's pending review with its comments.
    pub fn discard_pending_review(&self, review_id: &str) -> Result<(), GitHubError> {
        let _: IgnoredData = self.graphql(
            DELETE_REVIEW_MUTATION,
            &serde_json::json!({ "reviewId": review_id }),
        )?;
        Ok(())
    }

    /// Changes the text of a review comment the viewer may edit.
    pub fn update_review_comment(&self, comment_id: &str, body: &str) -> Result<(), GitHubError> {
        let _: IgnoredData = self.graphql(
            UPDATE_COMMENT_MUTATION,
            &serde_json::json!({ "id": comment_id, "body": body }),
        )?;
        Ok(())
    }

    /// Deletes a review comment the viewer may delete.
    pub fn delete_review_comment(&self, comment_id: &str) -> Result<(), GitHubError> {
        let _: IgnoredData = self.graphql(
            DELETE_COMMENT_MUTATION,
            &serde_json::json!({ "id": comment_id }),
        )?;
        Ok(())
    }

    /// Marks a conversation resolved (`is_resolved`), or unresolved again.
    pub fn set_thread_resolved(
        &self,
        thread_id: &str,
        is_resolved: bool,
    ) -> Result<(), GitHubError> {
        let mutation = if is_resolved {
            RESOLVE_THREAD_MUTATION
        } else {
            UNRESOLVE_THREAD_MUTATION
        };
        let _: IgnoredData =
            self.graphql(mutation, &serde_json::json!({ "threadId": thread_id }))?;
        Ok(())
    }
}

/// The variables of a review holding only a conversation on `lines` of
/// `path`, submitted at once as a comment with an empty body: GitHub's
/// single comment.
fn single_comment_variables(
    pull_request_node_id: &str,
    head_sha: &str,
    path: &str,
    lines: ThreadLines,
    body: &str,
) -> serde_json::Value {
    serde_json::json!({
        "pullRequestId": pull_request_node_id,
        "commit": head_sha,
        "threads": [draft_thread(path, lines, body)],
        "event": ReviewEvent::Comment.as_github(),
        "body": "",
    })
}

/// REST's request for one comment on a whole file of a pull request,
/// posted at once: where it goes and what it sends.
struct FileCommentRequest {
    /// `…/repos/{owner}/{repo}/pulls/{number}/comments`.
    url: String,
    /// `body`, `commit_id`, `path` and `subject_type: file`; no `line` or
    /// `side`, which would make it a line comment GitHub cannot place.
    body: serde_json::Value,
}

impl FileCommentRequest {
    /// The request for a comment on `path` of pull request `number` of
    /// `repo` with `body`, pinned to `head_sha`.
    fn new(repo: &RepoRef, number: u64, head_sha: &str, path: &str, body: &str) -> Self {
        Self {
            url: format!("{}/pulls/{number}/comments", repo.api_url()),
            body: serde_json::json!({
                "body": body,
                "commit_id": head_sha,
                "path": path,
                "subject_type": "file",
            }),
        }
    }
}

fn collect_review_pages(
    mut page: impl FnMut(Option<&str>) -> Result<(PullRequestReviewState, Option<String>), GitHubError>,
) -> Result<PullRequestReviewState, GitHubError> {
    let (mut state, mut next) = page(None)?;
    let mut seen = std::collections::HashSet::new();
    while let Some(cursor) = next {
        if !seen.insert(cursor.clone()) {
            return Err(graphql_error("GitHub repeated a thread cursor".into()));
        }
        let page = page(Some(&cursor))?;
        state.threads.extend(page.0.threads);
        next = page.1;
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review_submitting::{Verdict, new_review_variables, pending_thread_variables};
    use crate::{LineSide, NewReviewThread, NewThreadSubject};

    fn state() -> PullRequestReviewState {
        PullRequestReviewState {
            pull_request_node_id: "PR".into(),
            viewer_login: "reader".into(),
            viewer_is_author: false,
            pending_review_id: None,
            pending_review_commit: None,
            threads: vec![],
        }
    }
    /// A single comment is one review of event COMMENT with an empty body,
    /// pinned to the displayed head, holding exactly its thread (a range
    /// keeps its start line on the same side).
    #[test]
    fn single_comment_is_a_comment_review_of_exactly_its_thread() {
        let lines = ThreadLines {
            side: LineSide::New,
            line: 12,
            start_line: Some(10),
        };
        let variables = single_comment_variables(
            "PR_node",
            "shown",
            "src/widgets/gadget.rs",
            lines,
            "```suggestion\nlet size = 2;\n```",
        );
        assert_eq!(variables["pullRequestId"], "PR_node");
        assert_eq!(variables["commit"], "shown");
        assert_eq!(variables["event"], "COMMENT");
        assert_eq!(variables["body"], "");
        assert_eq!(
            variables["threads"],
            serde_json::json!([{
                "path": "src/widgets/gadget.rs",
                "body": "```suggestion\nlet size = 2;\n```",
                "line": 12,
                "side": "RIGHT",
                "startLine": 10,
                "startSide": "RIGHT",
            }])
        );
        for name in ["commitOID: $commit", "event: $event", "threads: $threads"] {
            assert!(ADD_REVIEW_MUTATION.contains(name), "{name}");
        }
    }

    /// A single comment sends a thread exactly as a draft goes at
    /// submission: the same fields as in a new review's threads and as one
    /// added to a pending review, and the same commit as a new review.
    #[test]
    fn single_comment_matches_a_draft_at_submission() {
        let lines = ThreadLines {
            side: LineSide::Old,
            line: 8,
            start_line: Some(6),
        };
        let thread = NewReviewThread {
            path: "src/widgets/gadget.rs".into(),
            subject: NewThreadSubject::Lines(lines),
            body: "Why not keep this?".into(),
        };
        let single =
            single_comment_variables("PR_node", "shown", &thread.path, lines, &thread.body);
        let submission = ReviewSubmission {
            head_sha: "shown".into(),
            event: ReviewEvent::Approve,
            body: "Looks good".into(),
            threads: vec![thread.clone()],
            replies: vec![],
        };
        for verdict in [Verdict::Now, Verdict::Later] {
            let submitted = new_review_variables("PR_node", &submission, verdict);
            assert_eq!(single["threads"], submitted["threads"]);
            assert_eq!(single["commit"], submitted["commit"]);
            assert_eq!(single["pullRequestId"], submitted["pullRequestId"]);
        }
        let pending = pending_thread_variables("R_1", &thread.path, lines, &thread.body);
        for field in ["path", "body", "line", "side", "startLine", "startSide"] {
            assert_eq!(single["threads"][0][field], pending[field], "{field}");
        }
        assert_eq!(pending["reviewId"], "R_1");
    }

    /// A single reply leaves the review id out, which the reply mutation
    /// declares optional; a reply in a submission names its pending review.
    #[test]
    fn single_reply_names_no_review_and_submitted_replies_do() {
        let single = reply_variables(None, "T_1", "Agreed.");
        assert_eq!(
            single,
            serde_json::json!({ "threadId": "T_1", "body": "Agreed." })
        );
        assert!(ADD_REPLY_MUTATION.contains("$reviewId: ID,"));
        let in_review = reply_variables(Some("R_1"), "T_1", "Agreed.");
        assert_eq!(in_review["reviewId"], "R_1");
        assert_eq!(in_review["threadId"], "T_1");
    }

    #[test]
    fn follows_thread_pages_until_complete_and_rejects_repeated_cursors() {
        let mut visits = Vec::new();
        collect_review_pages(|cursor| {
            visits.push(cursor.map(str::to_owned));
            Ok((state(), cursor.is_none().then(|| "page2".into())))
        })
        .unwrap();
        assert_eq!(visits, [None, Some("page2".into())]);
        assert!(collect_review_pages(|_| Ok((state(), Some("stuck".into())))).is_err());
    }

    /// A single file comment is REST's review comment with `subject_type:
    /// file`, pinned to the head, with no line or side: exactly the request
    /// GitHub answered 201 to (recorded 2026-12-03).
    #[test]
    fn single_file_comment_is_a_rest_comment_on_the_file() {
        let repo = RepoRef {
            owner: "octo".into(),
            name: "widgets".into(),
        };
        let body = "https://github.com/octo/widgets/blob/8d0e4d1b891fa68ae8b14a40765448f6627420fe/README.md#L100\n\nWhy?";
        let request = FileCommentRequest::new(
            &repo,
            3,
            "8d0e4d1b891fa68ae8b14a40765448f6627420fe",
            "README.md",
            body,
        );
        assert_eq!(
            request.url,
            "https://api.github.com/repos/octo/widgets/pulls/3/comments"
        );
        assert_eq!(
            request.body,
            serde_json::json!({
                "body": body,
                "commit_id": "8d0e4d1b891fa68ae8b14a40765448f6627420fe",
                "path": "README.md",
                "subject_type": "file",
            })
        );
        assert_eq!(crate::github_client::API_VERSION, "2022-11-28");
    }

    /// GitHub's answers to a single file comment: 201 is taken; 422 (what it
    /// answers for a line it cannot place, recorded 2026-12-03) is an API
    /// error with its status and message.
    #[test]
    fn reads_the_answers_to_a_single_file_comment() {
        use ureq::Body;
        use ureq::http::Response;

        let client = GitHubClient::new("unused");
        let answer = |status: u16, json: &str| {
            let response = Response::builder()
                .status(status)
                .body(Body::builder().reader(std::io::Cursor::new(json.as_bytes().to_vec())))
                .unwrap();
            client.read_response(response, &mut |_| {})
        };
        let created = answer(
            201,
            r#"{"id":1,"node_id":"PRRC_node","path":"README.md","subject_type":"file","diff_hunk":""}"#,
        );
        assert_eq!(created.unwrap().status, 201);
        let refused = answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequestReviewComment","code":"custom","field":"pull_request_review_thread.line","message":"could not be resolved"}],"status":"422"}"#,
        );
        assert!(matches!(
            &refused,
            Err(GitHubError::Api { status: 422, .. })
        ));
        assert_eq!(
            refused.err().map(|error| error.to_string()).as_deref(),
            Some("GitHub API returned 422: Validation Failed")
        );
    }
}
