//! Submitting a review: which mutations go to GitHub in which order, and
//! what each answer must hold. The requests go through [`ReviewMutations`],
//! so the order and the variables can be checked against recorded answers.

use serde::de::DeserializeOwned;

use crate::github_client::graphql_error;
use crate::review_queries::{
    ADD_FILE_THREAD_MUTATION, ADD_REPLY_MUTATION, ADD_REVIEW_MUTATION, ADD_THREAD_MUTATION,
    AddReviewData, AddThreadData, IgnoredData, SUBMIT_REVIEW_MUTATION,
};
use crate::{
    GitHubClient, GitHubError, NewThreadSubject, PullRequestReviewState, ReviewSubmission,
    SubmittedPart, ThreadLines,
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

/// Where a submission's parts go, decided once from the review state and
/// the submission.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SubmissionRoute {
    /// No pending review, no replies, no file conversations: one request
    /// creates the review with its line conversations and submits it.
    OneRequest,
    /// No pending review: one is created holding the line conversations,
    /// then file conversations and replies join it, then it is submitted.
    NewPendingReview,
    /// The viewer's pending review `review_id` (begun in the browser, or
    /// left by an earlier submission): every conversation joins it one by
    /// one, then the replies, then it is submitted.
    IntoPendingReview(String),
}

impl SubmissionRoute {
    /// The route of `submission` given the viewer's pending review.
    fn decide(pending_review_id: Option<&str>, submission: &ReviewSubmission) -> Self {
        let has_file_threads = submission
            .threads
            .iter()
            .any(|thread| thread.subject == NewThreadSubject::File);
        match (
            pending_review_id,
            submission.replies.is_empty(),
            has_file_threads,
        ) {
            (Some(review_id), _, _) => Self::IntoPendingReview(review_id.to_owned()),
            (None, true, false) => Self::OneRequest,
            (None, false, _) | (None, true, true) => Self::NewPendingReview,
        }
    }
}

/// Submits `submission` as the viewer's review through `requests`, as
/// [`SubmissionRoute`] decides: one request, or its parts into a pending
/// review (created first when there is none) one by one, then the review is
/// submitted. Each part GitHub takes is reported through `on_submitted` as
/// it is taken, and a new pending review as soon as it exists. A pending
/// review on another commit than the submission's head is refused before
/// anything is sent.
///
/// What a failure leaves on GitHub: before anything was taken, nothing;
/// after a pending review holds some parts (or none yet, once created), that
/// pending review stays, with every part reported as taken, visible only to
/// the viewer, who can submit it (a retry adds the remaining parts to it and
/// submits) or discard it.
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

    // The conversations, which leave the pending review the rest goes into.
    let review_id = match SubmissionRoute::decide(state.pending_review_id.as_deref(), submission) {
        SubmissionRoute::OneRequest => {
            let variables =
                new_review_variables(&state.pull_request_node_id, submission, Verdict::Now);
            let data: AddReviewData = requests.mutate(ADD_REVIEW_MUTATION, &variables)?;
            data.into_review_id().map_err(graphql_error)?;
            for index in 0..submission.threads.len() {
                on_submitted(SubmittedPart::Thread(index));
            }
            return Ok(());
        }
        SubmissionRoute::NewPendingReview => {
            // The line conversations go with the new review; GitHub's batch takes no file ones.
            let variables =
                new_review_variables(&state.pull_request_node_id, submission, Verdict::Later);
            let data: AddReviewData = requests.mutate(ADD_REVIEW_MUTATION, &variables)?;
            let review_id = data.into_review_id().map_err(graphql_error)?;
            on_submitted(SubmittedPart::PendingReview);
            for (index, thread) in submission.threads.iter().enumerate() {
                if matches!(thread.subject, NewThreadSubject::Lines(_)) {
                    on_submitted(SubmittedPart::Thread(index));
                }
            }
            add_threads(
                requests,
                &review_id,
                submission,
                ThreadsToAdd::FileOnly,
                on_submitted,
            )?;
            review_id
        }
        SubmissionRoute::IntoPendingReview(review_id) => {
            add_threads(
                requests,
                &review_id,
                submission,
                ThreadsToAdd::All,
                on_submitted,
            )?;
            review_id
        }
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
        &serde_json::json!({
            "reviewId": review_id, "event": submission.event.as_github(), "body": submission.body
        }),
    )?;
    Ok(())
}

/// Which of a submission's conversations [`add_threads`] adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThreadsToAdd {
    /// Every one, in order (into a pending review that existed before).
    All,
    /// Only those on a whole file (the line ones went with the new review).
    FileOnly,
}

/// Whether a new review is submitted with its verdict at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Submitted at once with the verdict and summary.
    Now,
    /// Left pending, its verdict given when it is submitted.
    Later,
}

/// Adds the submission's conversations chosen by `which` to pending review
/// `review_id`, one by one, in order. An answer without the new conversation
/// is a failure ([`GitHubError::ThreadNotCreated`]): GitHub answers so,
/// without an error, for a line outside every hunk, having created nothing.
fn add_threads(
    requests: &impl ReviewMutations,
    review_id: &str,
    submission: &ReviewSubmission,
    which: ThreadsToAdd,
    on_submitted: &mut dyn FnMut(SubmittedPart),
) -> Result<(), GitHubError> {
    for (index, thread) in submission.threads.iter().enumerate() {
        let (mutation, variables) = match (thread.subject, which) {
            (NewThreadSubject::Lines(_), ThreadsToAdd::FileOnly) => continue,
            (NewThreadSubject::Lines(lines), ThreadsToAdd::All) => (
                ADD_THREAD_MUTATION,
                pending_thread_variables(review_id, &thread.path, lines, &thread.body),
            ),
            (NewThreadSubject::File, ThreadsToAdd::All | ThreadsToAdd::FileOnly) => (
                ADD_FILE_THREAD_MUTATION,
                serde_json::json!({ "reviewId": review_id, "path": thread.path, "body": thread.body }),
            ),
        };
        let added: AddThreadData = requests.mutate(mutation, &variables)?;
        if !added.has_thread() {
            return Err(GitHubError::ThreadNotCreated {
                path: thread.path.clone(),
                line: thread.subject.line(),
            });
        }
        on_submitted(SubmittedPart::Thread(index));
    }
    Ok(())
}

/// The variables of a new review pinned to the submission's head, holding
/// its line conversations (`threads` is sent even when empty: GitHub takes
/// that as none); with [`Verdict::Now`] submitted at once with the verdict
/// and summary, else left pending.
pub(crate) fn new_review_variables(
    pr: &str,
    submission: &ReviewSubmission,
    verdict: Verdict,
) -> serde_json::Value {
    let threads: Vec<_> = submission
        .threads
        .iter()
        .filter_map(|thread| match thread.subject {
            NewThreadSubject::Lines(lines) => Some(draft_thread(&thread.path, lines, &thread.body)),
            NewThreadSubject::File => None,
        })
        .collect();
    let mut variables =
        serde_json::json!({"pullRequestId":pr,"commit":submission.head_sha,"threads":threads});
    match verdict {
        Verdict::Now => {
            variables["event"] = submission.event.as_github().into();
            variables["body"] = submission.body.as_str().into();
        }
        Verdict::Later => {}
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

/// The variables of a new conversation on `lines` of `path` added to
/// pending review `review_id`: its fields as in a
/// `DraftPullRequestReviewThread`, plus the review.
pub(crate) fn pending_thread_variables(
    review_id: &str,
    path: &str,
    lines: ThreadLines,
    body: &str,
) -> serde_json::Value {
    let mut variables = draft_thread(path, lines, body);
    variables["reviewId"] = review_id.into();
    variables
}

/// A new conversation on `lines` of `path` as GraphQL's
/// `DraftPullRequestReviewThread`.
pub(crate) fn draft_thread(path: &str, lines: ThreadLines, body: &str) -> serde_json::Value {
    serde_json::json!({
        "path": path,
        "body": body,
        "line": lines.line,
        "side": lines.side.as_github(),
        "startLine": lines.start_line,
        "startSide": lines.start_line.map(|_| lines.side.as_github()),
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;
    use crate::graphql_response::GraphQlResponse;
    use crate::{LineSide, NewReviewThread, NewThreadReply, ReviewEvent};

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
            (ADD_FILE_THREAD_MUTATION, "addPullRequestReviewThread(FILE)"),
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
                    subject: NewThreadSubject::Lines(ThreadLines {
                        side: LineSide::New,
                        line: 12,
                        start_line: None,
                    }),
                    body: "Why?".into(),
                },
                NewReviewThread {
                    path: "src/b.rs".into(),
                    subject: NewThreadSubject::Lines(ThreadLines {
                        side: LineSide::Old,
                        line: 8,
                        start_line: Some(6),
                    }),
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
                SubmittedPart::PendingReview,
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
        for (verdict, has_event) in [(Verdict::Now, true), (Verdict::Later, false)] {
            let variables = new_review_variables("PR", &submission, verdict);
            assert_eq!(variables["commit"], "head");
            assert_eq!(variables.get("event").is_some(), has_event);
        }
        assert!(ADD_REVIEW_MUTATION.contains("commitOID: $commit"));
        let mut pending = state(true);
        for commit in [None, Some("other".into())] {
            pending.pending_review_commit = commit;
            let answers = RecordedAnswers::new(&[]);
            let (result, parts) = submit(&answers, &pending, &submission);
            assert!(result.unwrap_err().to_string().contains("another revision"));
            assert_eq!(parts, []);
            assert_eq!(answers.sent(), []);
        }
    }

    /// `addPullRequestReviewThread` creating a file conversation, as GitHub
    /// answered it (recorded 2026-12-03, ids replaced, comments left out).
    const FILE_THREAD_CREATED: &str = r#"{"data":{"addPullRequestReviewThread":{"thread":{
        "id":"T_file","path":"README.md","line":1,"startLine":null,"originalLine":1,
        "diffSide":"RIGHT","subjectType":"FILE","isOutdated":false}}}}"#;

    /// A conversation on the whole of `README.md`, its body linking lines 100–110.
    fn file_thread() -> NewReviewThread {
        NewReviewThread {
            path: "README.md".into(),
            subject: NewThreadSubject::File,
            body: "https://github.com/octo/widgets/blob/8d0e4d1b891fa68ae8b14a40765448f6627420fe/README.md#L100-L110\n\nWhy?".into(),
        }
    }

    /// The variables adding [`file_thread`] to pending review `review_id`.
    fn file_thread_variables(review_id: &str) -> serde_json::Value {
        serde_json::json!({"reviewId": review_id, "path": "README.md", "body": file_thread().body})
    }

    /// Only file conversations and no pending review: an empty pending
    /// review is created (no event), each file conversation joins it, and
    /// it is submitted with the verdict.
    #[test]
    fn file_conversations_go_into_a_new_empty_pending_review() {
        let answers =
            RecordedAnswers::new(&[REVIEW_CREATED, FILE_THREAD_CREATED, REVIEW_SUBMITTED]);
        let submission = ReviewSubmission {
            threads: vec![file_thread()],
            ..submission(vec![])
        };
        let (result, parts) = submit(&answers, &state(false), &submission);
        result.unwrap();
        assert_eq!(
            answers.sent(),
            [
                (
                    "addPullRequestReview",
                    serde_json::json!({"pullRequestId": "PR", "commit": "head", "threads": []})
                ),
                (
                    "addPullRequestReviewThread(FILE)",
                    file_thread_variables("R_new")
                ),
                (
                    "submitPullRequestReview",
                    serde_json::json!({"reviewId": "R_new", "event": "APPROVE", "body": "Looks good"})
                ),
            ]
        );
        assert_eq!(
            parts,
            [SubmittedPart::PendingReview, SubmittedPart::Thread(0)]
        );
        assert!(ADD_FILE_THREAD_MUTATION.contains("subjectType: FILE"));
        assert!(!ADD_FILE_THREAD_MUTATION.contains("$line"));
    }

    /// Line and file conversations with a reply: the line ones go in the
    /// new pending review's batch, then the file one, then the reply, then
    /// the verdict; each part is reported with its own index.
    #[test]
    fn line_conversations_go_in_the_batch_and_file_ones_after_it() {
        let answers = RecordedAnswers::new(&[
            REVIEW_CREATED,
            FILE_THREAD_CREATED,
            REPLY_ADDED,
            REVIEW_SUBMITTED,
        ]);
        let mut submission = submission(vec![NewThreadReply {
            thread_id: "T_1".into(),
            body: "Agreed.".into(),
        }]);
        submission.threads.insert(1, file_thread());
        let (result, parts) = submit(&answers, &state(false), &submission);
        result.unwrap();
        assert_eq!(
            answers.sent(),
            [
                (
                    "addPullRequestReview",
                    serde_json::json!({"pullRequestId": "PR", "commit": "head", "threads": draft_threads()})
                ),
                (
                    "addPullRequestReviewThread(FILE)",
                    file_thread_variables("R_new")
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
                SubmittedPart::PendingReview,
                SubmittedPart::Thread(0),
                SubmittedPart::Thread(2),
                SubmittedPart::Thread(1),
                SubmittedPart::Reply(0)
            ]
        );
    }

    /// With a pending review, line and file conversations join it in their
    /// order, each by its own mutation.
    #[test]
    fn file_conversations_join_an_existing_pending_review_in_order() {
        let answers = RecordedAnswers::new(&[
            THREAD_CREATED,
            FILE_THREAD_CREATED,
            THREAD_CREATED,
            REVIEW_SUBMITTED,
        ]);
        let mut submission = submission(vec![]);
        submission.threads.insert(1, file_thread());
        let (result, parts) = submit(&answers, &state(true), &submission);
        result.unwrap();
        let sent: Vec<_> = answers.sent().into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            sent,
            [
                "addPullRequestReviewThread",
                "addPullRequestReviewThread(FILE)",
                "addPullRequestReviewThread",
                "submitPullRequestReview"
            ]
        );
        assert_eq!(answers.sent()[1].1, file_thread_variables("R_pending"));
        assert_eq!(
            parts,
            [
                SubmittedPart::Thread(0),
                SubmittedPart::Thread(1),
                SubmittedPart::Thread(2)
            ]
        );
    }

    /// A file conversation GitHub silently did not create stops the
    /// submission after the pending review was created: the review is
    /// reported (it stays on GitHub), the file conversation is not, and
    /// nothing is submitted.
    #[test]
    fn a_silently_refused_file_conversation_leaves_the_pending_review() {
        let answers = RecordedAnswers::new(&[REVIEW_CREATED, THREAD_REFUSED_SILENTLY]);
        let submission = ReviewSubmission {
            threads: vec![file_thread()],
            ..submission(vec![])
        };
        let (result, parts) = submit(&answers, &state(false), &submission);
        assert!(matches!(
            result,
            Err(GitHubError::ThreadNotCreated { path, line: None }) if path == "README.md"
        ));
        assert_eq!(parts, [SubmittedPart::PendingReview]);
        assert_eq!(answers.sent().len(), 2);
    }

    /// A refused batch (GitHub's answer to a line outside every hunk in
    /// `threads`, recorded 2026-12-03) creates no pending review and
    /// reports nothing.
    #[test]
    fn a_refused_batch_reports_nothing() {
        let refused = r#"{"data":{"addPullRequestReview":null},"errors":[{"type":"UNPROCESSABLE","path":["addPullRequestReview"],"locations":[{"line":2,"column":3}],"message":"Line could not be resolved"}]}"#;
        let answers = RecordedAnswers::new(&[refused]);
        let mut submission = submission(vec![]);
        submission.threads.push(file_thread());
        let (result, parts) = submit(&answers, &state(false), &submission);
        assert!(matches!(result, Err(GitHubError::GraphQl { .. })));
        assert_eq!(parts, []);
    }
}
