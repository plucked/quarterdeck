//! Submitting the GitHub review when it fails partway: which drafts are
//! forgotten (GitHub took them), what the status line says about the
//! pending review left on GitHub, and what Submit again sends.
//! GitHub's side is a stand-in passed to `submit_review_with`, which
//! reports the parts it takes as the client would; nothing is sent.

use std::sync::{Arc, Mutex};

use gpui::{Entity, VisualTestContext};
use qd_cache::{NoteAnchor, NoteDestination, NoteId, ReviewNote, ReviewScope};
use qd_github::{
    GitHubError, GraphQlDataShape, GraphQlProblem, LineSide, NewThreadSubject,
    PullRequestReviewState, SubmittedPart,
};

use super::cached_review::cached_services;
use super::comment_anywhere::{BASE, HEAD, revealed_fixture};
use crate::pull_request_detail::PullRequestDetail;
use crate::pull_request_detail::operation_status::OperationStatus;

/// What a stand-in for GitHub saw of one submission: the pending review it
/// was told about, and each conversation's subject and body.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Received {
    pending_review_id: Option<String>,
    threads: Vec<(NewThreadSubject, String)>,
}

/// A GitHub draft on new lines `start_line..=line` of `a.txt` at the shown revision.
fn draft(line: u32, start_line: Option<u32>, body: &str) -> ReviewNote {
    ReviewNote {
        id: NoteId::generate(),
        destination: NoteDestination::GitHub,
        scope: ReviewScope::PullRequest(1),
        path: "a.txt".into(),
        head_sha: Some(HEAD.into()),
        base_sha: Some(BASE.into()),
        excerpt: None,
        anchor: NoteAnchor::Line {
            side: LineSide::New,
            line,
            start_line,
        },
        body: body.into(),
        created_at: 0,
        updated_at: 0,
    }
}

/// The revealed fixture (lines 4–6 revealed) with `drafts`, as GitHub
/// drafts of pull request 1.
fn with_drafts<'a>(
    cx: &'a mut gpui::TestAppContext,
    directory: &std::path::Path,
    drafts: Vec<ReviewNote>,
) -> (Entity<PullRequestDetail>, &'a mut VisualTestContext) {
    let services = cached_services(cx, directory);
    cx.add_window_view(move |_, cx| {
        let mut detail = revealed_fixture(services, NoteDestination::GitHub, cx);
        detail.review.comments.notes = drafts;
        detail.refresh_comment_layout();
        detail
    })
}

/// Submits through a stand-in that records what it received, reports
/// `taken` as taken and answers `answer`; waits until the submission ends.
fn submit(
    pane: &Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
    taken: Vec<SubmittedPart>,
    answer: Result<(), GitHubError>,
) -> Received {
    let received = Arc::new(Mutex::new(None));
    let recorder = received.clone();
    visual.update(|_, app| {
        pane.update(app, |detail, cx| {
            detail.submit_review_with(
                move |state, submission, on_submitted| {
                    *recorder.lock().unwrap() = Some(Received {
                        pending_review_id: state.pending_review_id.clone(),
                        threads: submission
                            .threads
                            .iter()
                            .map(|thread| (thread.subject, thread.body.clone()))
                            .collect(),
                    });
                    for part in taken {
                        on_submitted(part);
                    }
                    answer
                },
                cx,
            );
        });
    });
    visual.run_until_parked();
    let received = received.lock().unwrap().take();
    received.expect("the submission reached GitHub's stand-in")
}

/// The bodies of the drafts still kept.
fn draft_bodies(pane: &Entity<PullRequestDetail>, visual: &mut VisualTestContext) -> Vec<String> {
    visual.update(|_, app| {
        pane.read(app)
            .review()
            .comments
            .notes
            .iter()
            .map(|note| note.body.clone())
            .collect()
    })
}

/// The status line's words.
fn status(pane: &Entity<PullRequestDetail>, visual: &mut VisualTestContext) -> String {
    visual.update(|_, app| match &pane.read(app).review().status {
        OperationStatus::Failed(text) | OperationStatus::Done(text) => text.to_string(),
        other => format!("{other:?}"),
    })
}

/// A conversations read showing the viewer's pending review `review_id` at `commit`.
fn read_with_pending_review(
    pane: &Entity<PullRequestDetail>,
    visual: &mut VisualTestContext,
    review_id: &str,
    commit: &str,
) {
    let state = PullRequestReviewState {
        pull_request_node_id: "PR_node".into(),
        viewer_login: "octocat".into(),
        viewer_is_author: false,
        pending_review_id: Some(review_id.into()),
        pending_review_commit: Some(commit.into()),
        threads: vec![],
    };
    visual.update(|_, app| {
        pane.update(app, |detail, cx| detail.take_in_review_state(Ok(state), cx));
    });
    visual.run_until_parked();
}

/// GitHub refusing the file conversation: an `UNPROCESSABLE` error on the mutation.
fn refused() -> GitHubError {
    GitHubError::GraphQl {
        message: "Could not add the comment".into(),
        problems: vec![GraphQlProblem {
            kind: Some("UNPROCESSABLE".into()),
            depth: 1,
        }],
        data: GraphQlDataShape::AllFieldsNull,
    }
}

/// A submission refused after its pending review took two line comments:
/// those two drafts are forgotten, the status counts them and says
/// discarding deletes them; once the read shows the pending review, Submit
/// again sends only the file comment left, into it, and finishes.
#[gpui::test]
fn submit_again_after_a_refusal_adds_only_the_rest(cx: &mut gpui::TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (pane, visual) = with_drafts(
        cx,
        directory.path(),
        vec![
            draft(2, None, "In the first hunk"),
            draft(8, None, "In the second hunk"),
            draft(5, None, "On a revealed line"),
        ],
    );

    // GitHub starts a pending review with both line comments, then refuses the file comment.
    let first = submit(
        &pane,
        visual,
        vec![
            SubmittedPart::PendingReview,
            SubmittedPart::Thread(0),
            SubmittedPart::Thread(1),
        ],
        Err(refused()),
    );
    assert_eq!(first.pending_review_id, None);
    assert_eq!(first.threads.len(), 3);
    assert_eq!(draft_bodies(&pane, visual), ["On a revealed line"]);
    assert_eq!(
        status(&pane, visual),
        "GitHub API returned 200: Could not add the comment. Your pending review on GitHub holds 2 comments from this review: Submit again to finish it, or discard it, which deletes them."
    );

    // The read shows the pending review; Submit again sends the rest into it.
    read_with_pending_review(&pane, visual, "PRR_1", HEAD);
    let second = submit(&pane, visual, vec![SubmittedPart::Thread(0)], Ok(()));
    assert_eq!(
        second,
        Received {
            pending_review_id: Some("PRR_1".into()),
            threads: vec![(
                NewThreadSubject::File,
                format!("https://github.com/owner/repo/blob/{HEAD}/a.txt#L5\n\nOn a revealed line")
            )],
        }
    );
    assert_eq!(draft_bodies(&pane, visual), Vec::<String>::new());
    assert_eq!(status(&pane, visual), "Review submitted.");
}

/// An unclear failure (the answer timed out) after one comment was taken
/// says GitHub may have taken it and to check before submitting again,
/// keeps the draft whose answer was lost, and Submit waits while the
/// conversations are read again (the offline client reads nothing, so the
/// check is marked running as `load_github_review` does with a client).
#[gpui::test]
fn an_unclear_failure_says_to_check_and_submit_waits_for_the_read(cx: &mut gpui::TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (pane, visual) = with_drafts(
        cx,
        directory.path(),
        vec![
            draft(2, None, "In the first hunk"),
            draft(5, None, "On a revealed line"),
        ],
    );

    // The pending review takes the line comment; the file comment's answer is lost.
    submit(
        &pane,
        visual,
        vec![SubmittedPart::PendingReview, SubmittedPart::Thread(0)],
        Err(GitHubError::Http(ureq::Error::Timeout(
            ureq::Timeout::Global,
        ))),
    );
    assert_eq!(draft_bodies(&pane, visual), ["On a revealed line"]);
    assert_eq!(
        status(&pane, visual),
        "http error: timeout: global. GitHub may have taken it anyway: check the conversation on GitHub before submitting again. Your pending review there holds at least 1 comment from this review; discarding it deletes that comment."
    );

    // While the read runs, Submit sends nothing; the read's end frees it.
    visual.update(|_, app| {
        pane.update(app, |detail, _| {
            detail.review_mut().failed_submission_check = true;
        });
    });
    let waits = visual.update(|_, app| {
        pane.update(app, |detail, cx| {
            detail.submit_review_with(|_, _, _| panic!("submitted while checking"), cx);
            detail.review().submission.is_none()
        })
    });
    assert!(waits);
    read_with_pending_review(&pane, visual, "PRR_1", HEAD);
    let is_checking = visual.update(|_, app| pane.read(app).review().failed_submission_check);
    assert!(!is_checking);
}

/// A pending review of another revision is refused before anything is
/// sent: the status says only that, with no word of anything waiting, and
/// every draft stays.
#[gpui::test]
fn a_pending_review_of_another_revision_keeps_its_own_message(cx: &mut gpui::TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (pane, visual) = with_drafts(
        cx,
        directory.path(),
        vec![draft(2, None, "In the first hunk")],
    );
    read_with_pending_review(&pane, visual, "PRR_old", BASE);
    submit(
        &pane,
        visual,
        vec![],
        Err(GitHubError::PendingReviewOfOtherRevision),
    );
    assert_eq!(draft_bodies(&pane, visual), ["In the first hunk"]);
    assert_eq!(
        status(&pane, visual),
        "The pending review belongs to another revision. Finish or discard it before submitting this review."
    );
}
