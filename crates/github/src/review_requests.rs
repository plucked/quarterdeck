use std::time::Duration;

use crate::github_client::graphql_error;
use crate::review_queries::{
    ADD_REPLY_MUTATION, ADD_REVIEW_MUTATION, ADD_THREAD_MUTATION, AddReviewData, AddThreadData,
    DELETE_COMMENT_MUTATION, DELETE_REVIEW_MUTATION, IgnoredData, PENDING_REVIEW_QUERY,
    PendingReviewData, RESOLVE_THREAD_MUTATION, REVIEW_STATE_QUERY, ReviewStateData,
    SUBMIT_REVIEW_MUTATION, UNRESOLVE_THREAD_MUTATION, UPDATE_COMMENT_MUTATION,
};
use crate::{
    GitHubClient, GitHubError, NewReviewThread, PullRequestReviewState, RepoRef, ReviewEvent,
    ReviewSubmission, SubmittedPart,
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
        if state.pending_review_id.is_some()
            && state.pending_review_commit.as_deref() != Some(&submission.head_sha)
        {
            return Err(graphql_error("The pending review belongs to another revision. Finish or discard it before submitting this review.".into()));
        }
        let event = submission.event.as_github();
        let immediate = state.pending_review_id.is_none() && submission.replies.is_empty();
        let review_id = if let Some(review_id) = &state.pending_review_id {
            self.add_threads(review_id, submission, on_submitted)?;
            review_id.clone()
        } else {
            let variables =
                new_review_variables(&state.pull_request_node_id, submission, immediate);
            let data: AddReviewData = self.graphql(ADD_REVIEW_MUTATION, &variables)?;
            let review_id = data.into_review_id().map_err(graphql_error)?;
            for index in 0..submission.threads.len() {
                on_submitted(SubmittedPart::Thread(index));
            }
            if immediate {
                return Ok(());
            }
            review_id
        };

        // The replies, then the verdict.
        for (index, reply) in submission.replies.iter().enumerate() {
            let _: IgnoredData = self.graphql(
                ADD_REPLY_MUTATION,
                &reply_variables(Some(&review_id), &reply.thread_id, &reply.body),
            )?;
            on_submitted(SubmittedPart::Reply(index));
        }
        let _: IgnoredData = self.graphql(
            SUBMIT_REVIEW_MUTATION,
            &serde_json::json!({ "reviewId": review_id, "event": event, "body": submission.body }),
        )?;
        Ok(())
    }

    /// Posts one new conversation on its own, as GitHub's "Add single
    /// comment" does: one request creating and submitting a review of event
    /// `COMMENT` with an empty body that holds only `thread`, pinned to
    /// `head_sha`, the displayed head. Nothing else of the viewer's goes with
    /// it. GitHub refuses it while the viewer has a pending review. An
    /// answer without GraphQL errors means GitHub took it. Given up after
    /// 30 s; then GitHub may or may not have taken it.
    pub fn add_single_comment(
        &self,
        pull_request_node_id: &str,
        head_sha: &str,
        thread: &NewReviewThread,
    ) -> Result<(), GitHubError> {
        let variables = single_comment_variables(pull_request_node_id, head_sha, thread);
        let _: IgnoredData =
            self.graphql_within(ADD_REVIEW_MUTATION, &variables, INTERACTIVE_REQUEST_TIMEOUT)?;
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

    /// Adds the submission's threads to pending review `review_id`, one by
    /// one. An answer without the new conversation is a failure
    /// ([`GitHubError::ThreadNotCreated`]): GitHub answers so, without an
    /// error, for a line outside every hunk, having created nothing.
    fn add_threads(
        &self,
        review_id: &str,
        submission: &ReviewSubmission,
        on_submitted: &mut dyn FnMut(SubmittedPart),
    ) -> Result<(), GitHubError> {
        for (index, thread) in submission.threads.iter().enumerate() {
            let added: AddThreadData = self.graphql(
                ADD_THREAD_MUTATION,
                &pending_thread_variables(review_id, thread),
            )?;
            if !added.has_thread() {
                return Err(GitHubError::ThreadNotCreated {
                    path: thread.path.clone(),
                    line: Some(thread.line),
                });
            }
            on_submitted(SubmittedPart::Thread(index));
        }
        Ok(())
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

fn new_review_variables(
    pr: &str,
    submission: &ReviewSubmission,
    immediate: bool,
) -> serde_json::Value {
    let threads: Vec<_> = submission.threads.iter().map(draft_thread).collect();
    let mut variables =
        serde_json::json!({"pullRequestId":pr,"commit":submission.head_sha,"threads":threads});
    if immediate {
        variables["event"] = submission.event.as_github().into();
        variables["body"] = submission.body.as_str().into();
    }
    variables
}

/// The variables of a review holding only `thread`, submitted at once as a
/// comment with an empty body: GitHub's single comment.
fn single_comment_variables(
    pull_request_node_id: &str,
    head_sha: &str,
    thread: &NewReviewThread,
) -> serde_json::Value {
    let submission = ReviewSubmission {
        head_sha: head_sha.to_owned(),
        event: ReviewEvent::Comment,
        body: String::new(),
        threads: vec![thread.clone()],
        replies: vec![],
    };
    new_review_variables(pull_request_node_id, &submission, true)
}

/// The variables of a reply to `thread_id`: inside pending review
/// `review_id`, or, without one, left out so the reply is posted on its own.
fn reply_variables(review_id: Option<&str>, thread_id: &str, body: &str) -> serde_json::Value {
    let mut variables = serde_json::json!({ "threadId": thread_id, "body": body });
    if let Some(review_id) = review_id {
        variables["reviewId"] = review_id.into();
    }
    variables
}

/// The variables of a new thread added to pending review `review_id`: the
/// thread's fields as in a `DraftPullRequestReviewThread`, plus the review.
fn pending_thread_variables(review_id: &str, thread: &NewReviewThread) -> serde_json::Value {
    let mut variables = draft_thread(thread);
    variables["reviewId"] = review_id.into();
    variables
}

/// A new thread as GraphQL's `DraftPullRequestReviewThread`.
fn draft_thread(thread: &NewReviewThread) -> serde_json::Value {
    serde_json::json!({
        "path": thread.path,
        "body": thread.body,
        "line": thread.line,
        "side": thread.side.as_github(),
        "startLine": thread.start_line,
        "startSide": thread.start_line.map(|_| thread.side.as_github()),
    })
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
    use crate::LineSide;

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
    #[test]
    fn every_new_review_binds_the_displayed_head_and_pending_mismatch_is_rejected() {
        let submission = ReviewSubmission {
            head_sha: "shown".into(),
            event: ReviewEvent::Approve,
            body: "Looks good".into(),
            threads: vec![],
            replies: vec![],
        };
        for immediate in [true, false] {
            let variables = new_review_variables("PR", &submission, immediate);
            assert_eq!(variables["commit"], "shown");
            assert_eq!(variables.get("event").is_some(), immediate);
        }
        assert!(ADD_REVIEW_MUTATION.contains("commitOID: $commit"));
        let mut pending = state();
        pending.pending_review_id = Some("R".into());
        for commit in [None, Some("other".into())] {
            pending.pending_review_commit = commit;
            let error = GitHubClient::new("unused")
                .submit_review(&pending, &submission, &mut |_| {
                    panic!("published a mismatched draft")
                })
                .unwrap_err();
            assert!(error.to_string().contains("another revision"));
        }
    }

    /// A single comment is one review of event COMMENT with an empty body,
    /// pinned to the displayed head, holding exactly its thread (a range
    /// keeps its start line on the same side).
    #[test]
    fn single_comment_is_a_comment_review_of_exactly_its_thread() {
        let thread = NewReviewThread {
            path: "src/widgets/gadget.rs".into(),
            side: LineSide::New,
            line: 12,
            start_line: Some(10),
            body: "```suggestion\nlet size = 2;\n```".into(),
        };
        let variables = single_comment_variables("PR_node", "shown", &thread);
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
        let thread = NewReviewThread {
            path: "src/widgets/gadget.rs".into(),
            side: LineSide::Old,
            line: 8,
            start_line: Some(6),
            body: "Why not keep this?".into(),
        };
        let single = single_comment_variables("PR_node", "shown", &thread);
        let submission = ReviewSubmission {
            head_sha: "shown".into(),
            event: ReviewEvent::Approve,
            body: "Looks good".into(),
            threads: vec![thread.clone()],
            replies: vec![],
        };
        for immediate in [true, false] {
            let submitted = new_review_variables("PR_node", &submission, immediate);
            assert_eq!(single["threads"], submitted["threads"]);
            assert_eq!(single["commit"], submitted["commit"]);
            assert_eq!(single["pullRequestId"], submitted["pullRequestId"]);
        }
        let pending = pending_thread_variables("R_1", &thread);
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
}
