//! Submitting a review: which mutations go to GitHub in which order, and
//! what each answer must hold. The requests go through [`ReviewMutations`],
//! so the order and the variables can be checked against recorded answers.

use serde::de::DeserializeOwned;

use crate::github_client::graphql_error;
use crate::review_queries::{
    ADD_REPLY_MUTATION, ADD_REVIEW_MUTATION, ADD_THREAD_MUTATION, AddReviewData, AddThreadData,
    IgnoredData, SUBMIT_REVIEW_MUTATION,
};
use crate::{
    GitHubClient, GitHubError, NewReviewThread, PullRequestReviewState, ReviewSubmission,
    SubmittedPart,
};

/// Sends one GraphQL mutation of a review submission and decodes its data:
/// the GitHub client, or recorded answers in tests.
pub(crate) trait ReviewMutations {
    /// Sends `mutation` with `variables`; GraphQL errors fail as
    /// [`GitHubError::GraphQl`], as [`GitHubClient`]'s requests do.
    fn mutate<T: DeserializeOwned>(
        &self,
        mutation: &str,
        variables: &serde_json::Value,
    ) -> Result<T, GitHubError>;
}

impl ReviewMutations for GitHubClient {
    fn mutate<T: DeserializeOwned>(
        &self,
        mutation: &str,
        variables: &serde_json::Value,
    ) -> Result<T, GitHubError> {
        self.graphql(mutation, variables)
    }
}

/// Submits `submission` as the viewer's review through `requests`. Without
/// replies or a pending review it is one request; otherwise the threads and
/// replies go into the pending review (created first when there is none)
/// one by one, reported through `on_submitted` as GitHub takes them, then
/// the review is submitted. A pending review on another commit than the
/// submission's head is refused before anything is sent.
pub(crate) fn submit_review_with(
    requests: &impl ReviewMutations,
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

    // The threads: into the pending review one by one, or with a new review in one request.
    let review_id = if let Some(review_id) = &state.pending_review_id {
        add_threads(requests, review_id, submission, on_submitted)?;
        review_id.clone()
    } else {
        let variables = new_review_variables(&state.pull_request_node_id, submission, immediate);
        let data: AddReviewData = requests.mutate(ADD_REVIEW_MUTATION, &variables)?;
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
        let _: IgnoredData = requests.mutate(
            ADD_REPLY_MUTATION,
            &reply_variables(Some(&review_id), &reply.thread_id, &reply.body),
        )?;
        on_submitted(SubmittedPart::Reply(index));
    }
    let _: IgnoredData = requests.mutate(
        SUBMIT_REVIEW_MUTATION,
        &serde_json::json!({ "reviewId": review_id, "event": event, "body": submission.body }),
    )?;
    Ok(())
}

/// Adds the submission's threads to pending review `review_id`, one by
/// one. An answer without the new conversation is a failure
/// ([`GitHubError::ThreadNotCreated`]): GitHub answers so, without an
/// error, for a line outside every hunk, having created nothing.
fn add_threads(
    requests: &impl ReviewMutations,
    review_id: &str,
    submission: &ReviewSubmission,
    on_submitted: &mut dyn FnMut(SubmittedPart),
) -> Result<(), GitHubError> {
    for (index, thread) in submission.threads.iter().enumerate() {
        let added: AddThreadData = requests.mutate(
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

/// The variables of a new review holding the submission's threads: pinned to
/// its head, and, when `immediate`, submitted at once with its verdict and
/// summary; else left pending.
pub(crate) fn new_review_variables(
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

/// The variables of a reply to `thread_id`: inside pending review
/// `review_id`, or, without one, left out so the reply is posted on its own.
pub(crate) fn reply_variables(
    review_id: Option<&str>,
    thread_id: &str,
    body: &str,
) -> serde_json::Value {
    let mut variables = serde_json::json!({ "threadId": thread_id, "body": body });
    if let Some(review_id) = review_id {
        variables["reviewId"] = review_id.into();
    }
    variables
}

/// The variables of a new thread added to pending review `review_id`: the
/// thread's fields as in a `DraftPullRequestReviewThread`, plus the review.
pub(crate) fn pending_thread_variables(
    review_id: &str,
    thread: &NewReviewThread,
) -> serde_json::Value {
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;
    use crate::graphql_response::GraphQlResponse;
    use crate::{LineSide, NewThreadReply, ReviewEvent};

    /// GitHub's answers to a submission's mutations, in order, recorded
    /// from real answers (node ids replaced), and the requests sent.
    struct RecordedAnswers {
        answers: RefCell<VecDeque<&'static str>>,
        sent: RefCell<Vec<(&'static str, serde_json::Value)>>,
    }

    impl RecordedAnswers {
        fn new(answers: &[&'static str]) -> Self {
            Self {
                answers: RefCell::new(answers.iter().copied().collect()),
                sent: RefCell::default(),
            }
        }

        /// The mutations sent, by name, with their variables.
        fn sent(&self) -> Vec<(&'static str, serde_json::Value)> {
            self.sent.borrow().clone()
        }
    }

    impl ReviewMutations for RecordedAnswers {
        fn mutate<T: DeserializeOwned>(
            &self,
            mutation: &str,
            variables: &serde_json::Value,
        ) -> Result<T, GitHubError> {
            self.sent
                .borrow_mut()
                .push((mutation_name(mutation), variables.clone()));
            let answer = self
                .answers
                .borrow_mut()
                .pop_front()
                .expect("a request no answer was recorded for");
            GraphQlResponse::<T>::parse(answer)?.into_data()
        }
    }

    /// The name of one of the review mutations.
    fn mutation_name(mutation: &str) -> &'static str {
        [
            (ADD_REVIEW_MUTATION, "addPullRequestReview"),
            (ADD_THREAD_MUTATION, "addPullRequestReviewThread"),
            (ADD_REPLY_MUTATION, "addPullRequestReviewThreadReply"),
            (SUBMIT_REVIEW_MUTATION, "submitPullRequestReview"),
        ]
        .into_iter()
        .find_map(|(text, name)| (text == mutation).then_some(name))
        .expect("an unknown mutation")
    }

    /// `addPullRequestReview` creating review `R_new`.
    const REVIEW_CREATED: &str =
        r#"{"data":{"addPullRequestReview":{"pullRequestReview":{"id":"R_new"}}}}"#;
    /// `addPullRequestReviewThread` creating a conversation.
    const THREAD_CREATED: &str =
        r#"{"data":{"addPullRequestReviewThread":{"thread":{"id":"T_new"}}}}"#;
    /// GitHub's silent refusal of a line outside every hunk (recorded 2026-12-03).
    const THREAD_REFUSED_SILENTLY: &str =
        r#"{"data":{"addPullRequestReviewThread":{"thread":null}}}"#;
    /// `addPullRequestReviewThreadReply` adding a comment.
    const REPLY_ADDED: &str =
        r#"{"data":{"addPullRequestReviewThreadReply":{"comment":{"id":"C_new"}}}}"#;
    /// `submitPullRequestReview` submitting the review.
    const REVIEW_SUBMITTED: &str =
        r#"{"data":{"submitPullRequestReview":{"pullRequestReview":{"id":"R_new"}}}}"#;

    /// A review state without a pending review, or with `R_pending` on `head`.
    fn state(pending: bool) -> PullRequestReviewState {
        PullRequestReviewState {
            pull_request_node_id: "PR".into(),
            viewer_login: "reader".into(),
            viewer_is_author: false,
            pending_review_id: pending.then(|| "R_pending".into()),
            pending_review_commit: pending.then(|| "head".into()),
            threads: vec![],
        }
    }

    /// An approval of `head` with two line threads (one a range on the old
    /// side) and the replies given.
    fn submission(replies: Vec<NewThreadReply>) -> ReviewSubmission {
        ReviewSubmission {
            head_sha: "head".into(),
            event: ReviewEvent::Approve,
            body: "Looks good".into(),
            threads: vec![
                NewReviewThread {
                    path: "src/a.rs".into(),
                    side: LineSide::New,
                    line: 12,
                    start_line: None,
                    body: "Why?".into(),
                },
                NewReviewThread {
                    path: "src/b.rs".into(),
                    side: LineSide::Old,
                    line: 8,
                    start_line: Some(6),
                    body: "Keep this".into(),
                },
            ],
            replies,
        }
    }

    /// The two threads of [`submission`] as GraphQL's draft threads.
    fn draft_threads() -> serde_json::Value {
        serde_json::json!([
            {"path":"src/a.rs","body":"Why?","line":12,"side":"RIGHT","startLine":null,"startSide":null},
            {"path":"src/b.rs","body":"Keep this","line":8,"side":"LEFT","startLine":6,"startSide":"LEFT"},
        ])
    }

    /// Submits through `answers`, returning the result and the parts reported.
    fn submit(
        answers: &RecordedAnswers,
        state: &PullRequestReviewState,
        submission: &ReviewSubmission,
    ) -> (Result<(), GitHubError>, Vec<SubmittedPart>) {
        let mut parts = Vec::new();
        let result = submit_review_with(answers, state, submission, &mut |part| parts.push(part));
        (result, parts)
    }

    /// Without a pending review or replies, one request creates and submits
    /// the review with every thread.
    #[test]
    fn a_review_without_replies_is_one_request() {
        let answers = RecordedAnswers::new(&[REVIEW_CREATED]);
        let (result, parts) = submit(&answers, &state(false), &submission(vec![]));
        result.unwrap();
        assert_eq!(
            answers.sent(),
            [(
                "addPullRequestReview",
                serde_json::json!({
                    "pullRequestId": "PR", "commit": "head", "threads": draft_threads(),
                    "event": "APPROVE", "body": "Looks good",
                })
            )]
        );
        assert_eq!(parts, [SubmittedPart::Thread(0), SubmittedPart::Thread(1)]);
    }

    /// With replies, the threads go into a new pending review, then the
    /// replies into it, then the verdict.
    #[test]
    fn replies_go_into_a_new_pending_review_before_the_verdict() {
        let answers = RecordedAnswers::new(&[REVIEW_CREATED, REPLY_ADDED, REVIEW_SUBMITTED]);
        let replies = vec![NewThreadReply {
            thread_id: "T_1".into(),
            body: "Agreed.".into(),
        }];
        let (result, parts) = submit(&answers, &state(false), &submission(replies));
        result.unwrap();
        assert_eq!(
            answers.sent(),
            [
                (
                    "addPullRequestReview",
                    serde_json::json!({"pullRequestId": "PR", "commit": "head", "threads": draft_threads()})
                ),
                (
                    "addPullRequestReviewThreadReply",
                    serde_json::json!({"threadId": "T_1", "body": "Agreed.", "reviewId": "R_new"})
                ),
                (
                    "submitPullRequestReview",
                    serde_json::json!({"reviewId": "R_new", "event": "APPROVE", "body": "Looks good"})
                ),
            ]
        );
        assert_eq!(
            parts,
            [
                SubmittedPart::Thread(0),
                SubmittedPart::Thread(1),
                SubmittedPart::Reply(0)
            ]
        );
    }

    /// With a pending review, each thread is added to it, then it is submitted.
    #[test]
    fn threads_join_an_existing_pending_review_one_by_one() {
        let answers = RecordedAnswers::new(&[THREAD_CREATED, THREAD_CREATED, REVIEW_SUBMITTED]);
        let (result, parts) = submit(&answers, &state(true), &submission(vec![]));
        result.unwrap();
        let threads = draft_threads();
        let mut first = threads[0].clone();
        first["reviewId"] = "R_pending".into();
        let mut second = threads[1].clone();
        second["reviewId"] = "R_pending".into();
        assert_eq!(
            answers.sent(),
            [
                ("addPullRequestReviewThread", first),
                ("addPullRequestReviewThread", second),
                (
                    "submitPullRequestReview",
                    serde_json::json!({"reviewId": "R_pending", "event": "APPROVE", "body": "Looks good"})
                ),
            ]
        );
        assert_eq!(parts, [SubmittedPart::Thread(0), SubmittedPart::Thread(1)]);
    }

    /// A thread GitHub silently did not create stops the submission there:
    /// the thread before it stays reported, nothing after it is sent.
    #[test]
    fn a_silent_refusal_stops_the_submission() {
        let answers = RecordedAnswers::new(&[THREAD_CREATED, THREAD_REFUSED_SILENTLY]);
        let (result, parts) = submit(&answers, &state(true), &submission(vec![]));
        assert!(matches!(
            result,
            Err(GitHubError::ThreadNotCreated { path, line: Some(8) }) if path == "src/b.rs"
        ));
        assert_eq!(parts, [SubmittedPart::Thread(0)]);
        assert_eq!(answers.sent().len(), 2);
    }

    /// Every new review is pinned to the displayed head; a pending review on
    /// another commit (or none known) is refused before anything is sent.
    #[test]
    fn every_new_review_binds_the_displayed_head_and_pending_mismatch_is_rejected() {
        let submission = ReviewSubmission {
            threads: vec![],
            ..submission(vec![])
        };
        for immediate in [true, false] {
            let variables = new_review_variables("PR", &submission, immediate);
            assert_eq!(variables["commit"], "head");
            assert_eq!(variables.get("event").is_some(), immediate);
        }
        assert!(ADD_REVIEW_MUTATION.contains("commitOID: $commit"));
        let mut pending = state(true);
        for commit in [None, Some("other".into())] {
            pending.pending_review_commit = commit;
            let answers = RecordedAnswers::new(&[]);
            let (result, parts) = submit(&answers, &pending, &submission);
            assert!(result.unwrap_err().to_string().contains("another revision"));
            assert!(parts.is_empty() && answers.sent().is_empty());
        }
    }
}
