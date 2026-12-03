use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::Context;
use qd_cache::{NoteDestination, ReviewNote, ReviewScope, ReviewSummary};
use qd_github::{GitHubError, PullRequestReviewState, ReviewEvent, SubmittedPart};

use super::collected_submission::CollectedSubmission;
use super::detail_event::DetailEvent;
use super::file_comment_links::FileCommentLinks;
use super::operation_status::OperationStatus;
use super::pending_review_on_github::PendingReviewOnGitHub;
use super::pull_request_detail::PullRequestDetail;
use super::review_target::ReviewTarget;
use super::thread_resolution::ThreadResolution;
use crate::avatar_images::AvatarImages;
use crate::ui_state::{ReviewChange, UiStateRecorder};

/// Said when a draft's lines are of an earlier revision than the one shown.
const OUTDATED_DRAFT: &str = "An outdated draft refers to earlier code. Recreate it on the current diff and remove the old draft before submitting.";

impl PullRequestDetail {
    /// Whether the shown files can take GitHub comments (a single pull request).
    pub(super) fn can_review_on_github(&self) -> bool {
        *self.target() == ReviewTarget::Layer
    }

    /// What file comments' links are written against: the shown pull
    /// request's repository and the shown head and base; `None` while no
    /// pull request shows.
    pub(super) fn file_comment_links(&self) -> Option<FileCommentLinks> {
        Some(FileCommentLinks::new(
            self.pull_request()?.repo.clone(),
            self.shown_head_sha.clone(),
            self.shown_base_sha.clone(),
        ))
    }

    /// Reads GitHub's conversations and the viewer's pending review for the
    /// shown pull request, following any additional thread and comment
    /// pages; combined reviews have none. Says whether a read started (not
    /// without a client, a single pull request or one shown). A finished read
    /// ends the check after a failed single comment.
    pub(super) fn load_github_review(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_review_on_github() {
            return false;
        }
        let Some(pull_request) = self.pull_request().cloned() else {
            return false;
        };
        let Ok(client) = self.services().github.clone() else {
            return false;
        };
        self.review_mut().comments.is_loading_github = true;
        cx.notify();
        let task = cx.spawn(async move |detail, cx| {
            let state = cx
                .background_executor()
                .spawn(async move { client.review_state(&pull_request.repo, pull_request.number) })
                .await;
            detail
                .update(cx, |detail, cx| detail.take_in_review_state(state, cx))
                .ok();
        });
        self.review_mut().load_task = Some(task);
        true
    }

    /// Takes in a read of GitHub's conversations: the state shown, or the
    /// error saying why it could not be read (the last state read stays).
    /// The read also ends the check after an unclear single-comment
    /// failure, telling it whether the read succeeded, and the open editor's
    /// row is measured again, since its hint can change.
    pub(super) fn take_in_review_state(
        &mut self,
        state: Result<PullRequestReviewState, GitHubError>,
        cx: &mut Context<Self>,
    ) {
        let is_read = state.is_ok();
        let comments = &mut self.review_mut().comments;
        comments.is_loading_github = false;
        match state {
            Ok(state) => {
                comments.github_error = None;
                // Only thread changes affect the inline cards, their authors and row heights.
                let threads_changed = comments
                    .github
                    .as_ref()
                    .map_or(&[][..], |shown| &shown.threads)
                    != state.threads;
                if threads_changed {
                    AvatarImages::load(
                        cx,
                        state
                            .threads
                            .iter()
                            .flat_map(|thread| &thread.comments)
                            .map(|comment| comment.author_avatar_url.clone()),
                    );
                }
                comments.github = Some(state);
                if threads_changed {
                    self.rebuild_rows_in_place();
                }
            }
            Err(error) => comments.github_error = Some(format!("{error:#}").into()),
        }
        self.finish_failed_post_check(is_read);
        self.remeasure_editor_row();
        cx.notify();
    }

    /// Runs one GitHub call off the main thread, saying what it does, then
    /// reads the conversations again so the diff shows the result.
    pub(super) fn run_github_action(
        &mut self,
        message: &'static str,
        cx: &mut Context<Self>,
        action: impl FnOnce(&qd_github::GitHubClient) -> Result<(), qd_github::GitHubError>
        + Send
        + 'static,
    ) {
        let Ok(client) = self.services().github.clone() else {
            self.review_mut().status = OperationStatus::Failed("GitHub is not connected.".into());
            cx.notify();
            return;
        };
        self.review_mut().status = OperationStatus::Working(message.into());
        cx.notify();
        let task = cx.spawn(async move |detail, cx| {
            let done = cx
                .background_executor()
                .spawn(async move { action(&client) })
                .await;
            detail
                .update(cx, |detail, cx| {
                    detail.review_mut().status = match done {
                        Ok(()) => OperationStatus::Idle,
                        Err(error) => OperationStatus::Failed(format!("{error:#}").into()),
                    };
                    detail.load_github_review(cx);
                    cx.notify();
                })
                .ok();
        });
        self.review_mut().action_task = Some(task);
    }

    /// Deletes a GitHub comment the viewer may delete (at once).
    pub(super) fn delete_github_comment(&mut self, comment_id: String, cx: &mut Context<Self>) {
        self.run_github_action("Deleting the comment on GitHub…", cx, move |client| {
            client.delete_review_comment(&comment_id)
        });
    }

    /// Resolves a GitHub conversation, or reopens it (at once).
    pub(super) fn set_thread_resolution(
        &mut self,
        thread_id: String,
        resolution: ThreadResolution,
        cx: &mut Context<Self>,
    ) {
        let is_resolved = resolution.is_resolved_after();
        self.run_github_action(resolution.working_message(), cx, move |client| {
            client.set_thread_resolved(&thread_id, is_resolved)
        });
    }

    /// Discards the viewer's pending review on GitHub with its comments.
    pub(super) fn discard_pending_review(&mut self, cx: &mut Context<Self>) {
        let Some(review_id) = self
            .review()
            .comments
            .github
            .as_ref()
            .and_then(|state| state.pending_review_id.clone())
        else {
            return;
        };
        self.run_github_action("Discarding the pending review…", cx, move |client| {
            client.discard_pending_review(&review_id)
        });
    }

    /// Submits the GitHub review: the drafts and replies, the verdict and the
    /// summary. Drafts GitHub took are dropped as it takes them, so a retry
    /// after a failure does not post them twice. Does nothing while a
    /// submission runs: its drafts are still there, and a second click would
    /// post them as a second review.
    pub(super) fn submit_review(&mut self, cx: &mut Context<Self>) {
        if self.review().submission.is_some() {
            return;
        }
        // A single comment on its way could meet the pending review a submission starts.
        if self.review().single_post.is_some() {
            self.review_mut().status = OperationStatus::Failed(
                "A comment is still being posted to GitHub. Submit once it is done.".into(),
            );
            cx.notify();
            return;
        }
        let (Some(state), Ok(client)) = (
            self.review().comments.github.clone(),
            self.services().github.clone(),
        ) else {
            return;
        };
        let Some(ReviewScope::PullRequest(pull_request_id)) = self.review_scope().cloned() else {
            return;
        };

        let original_summary = self.review().comments.summary.clone();
        let Some(CollectedSubmission {
            mut submission,
            thread_notes,
            reply_notes,
        }) = self.collect_submission(&original_summary, cx)
        else {
            return;
        };
        let had_pending_review = state.pending_review_id.is_some();
        // GitHub refuses approving or requesting changes on one's own pull request.
        if state.viewer_is_author {
            submission.event = ReviewEvent::Comment;
        }

        self.review_mut().status = OperationStatus::Working("Submitting the review…".into());
        cx.notify();
        let task = cx.spawn(async move |detail, cx| {
            // Submit off the main thread, hearing which drafts GitHub took.
            let (taken_sender, mut taken) = mpsc::unbounded();
            let submitted = cx.background_executor().spawn(async move {
                client.submit_review(&state, &submission, &mut |part| {
                    taken_sender.unbounded_send(part).ok();
                })
            });
            // A pending review begun earlier holds what GitHub takes from the start.
            let mut pending_review = if had_pending_review {
                PendingReviewOnGitHub::Holding
            } else {
                PendingReviewOnGitHub::None
            };
            while let Some(part) = taken.next().await {
                let id = match part {
                    SubmittedPart::PendingReview => {
                        pending_review = PendingReviewOnGitHub::Holding;
                        None
                    }
                    SubmittedPart::Thread(index) => thread_notes.get(index).copied(),
                    SubmittedPart::Reply(index) => reply_notes.get(index).copied(),
                };
                let dropped = detail.update(cx, |detail, cx| {
                    if let Some(id) = id {
                        detail.forget_note(id, cx);
                    }
                });
                if dropped.is_err() {
                    return;
                }
            }
            let submitted = submitted.await;
            detail
                .update(cx, |detail, cx| {
                    detail.finish_submission(
                        pull_request_id,
                        submitted,
                        pending_review,
                        &original_summary,
                        cx,
                    );
                })
                .ok();
        });
        self.review_mut().submission = Some(task);
        // Comment now waits while a submission runs, and its hint says so.
        self.remeasure_editor_row();
        cx.notify();
    }

    /// The review to submit from the GitHub drafts and `summary`, each
    /// draft on its lines inside the patch and on its file beyond it; `None`
    /// when it cannot go, the status line saying why (an outdated draft, a
    /// draft beyond the patch whose lines cannot be linked), or while no
    /// head shows.
    fn collect_submission(
        &mut self,
        summary: &ReviewSummary,
        cx: &mut Context<Self>,
    ) -> Option<CollectedSubmission> {
        // Every draft must be of the shown revision: line numbers name code only there.
        let drafts: Vec<ReviewNote> = self
            .review()
            .comments
            .notes_to(NoteDestination::GitHub)
            .cloned()
            .collect();
        if drafts.iter().any(|note| {
            !note.matches_revision(self.shown_head_sha(), self.shown_base_sha.as_deref())
        }) {
            return self.refuse_submission(OUTDATED_DRAFT, cx);
        }

        // Each draft goes on its lines inside the patch, on its file beyond it.
        let head_sha = self.shown_head_sha()?.to_owned();
        let links = self.file_comment_links()?;
        match CollectedSubmission::collect(&drafts, summary, head_sha, self.loaded_files(), &links)
        {
            Ok(collected) => Some(collected),
            Err(reason) => self.refuse_submission(reason, cx),
        }
    }

    /// Says in the status line why the review cannot be submitted; no
    /// submission, for the caller to return.
    fn refuse_submission(
        &mut self,
        reason: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<CollectedSubmission> {
        self.review_mut().status = OperationStatus::Failed(reason.into());
        cx.notify();
        None
    }

    /// Takes in how the submission of pull request `pull_request_id`'s
    /// review ended: its saved summary goes once submitted, and while that
    /// pull request still shows, the review tab says how it went (a failure
    /// with a pending review on GitHub says what it holds and what to do)
    /// and the conversations are read again.
    fn finish_submission(
        &mut self,
        pull_request_id: u64,
        submitted: Result<(), GitHubError>,
        pending_review: PendingReviewOnGitHub,
        original_summary: &ReviewSummary,
        cx: &mut Context<Self>,
    ) {
        // This task ends here: let go of its handle without cancelling it.
        if let Some(task) = self.review_mut().submission.take() {
            task.detach();
        }
        self.remeasure_editor_row();

        // The saved summary of a submitted review goes, whatever shows now.
        if submitted.is_ok() {
            cx.emit(DetailEvent::PullRequestChanged(pull_request_id));
            UiStateRecorder::record_review_change(
                cx,
                ReviewChange::DeleteSummary(pull_request_id, original_summary.clone()),
            );
        }

        // Another pull request or range shows now: its review stays as it is.
        if self.review_scope() != Some(&ReviewScope::PullRequest(pull_request_id)) {
            cx.notify();
            return;
        }

        // Say how it went and read the conversations again.
        self.review_mut().status = match submitted {
            Ok(()) if self.review().comments.summary != *original_summary => {
                OperationStatus::Done("Review submitted. Your newer draft was kept.".into())
            }
            Ok(()) => {
                self.review_mut().comments.summary = ReviewSummary::default();
                if let Some(area) = self.review().summary_editor.clone() {
                    area.update(cx, |area, cx| area.set_text("", cx));
                }
                OperationStatus::Done("Review submitted.".into())
            }
            Err(error) => OperationStatus::Failed(pending_review.failure_status(&error).into()),
        };
        self.load_github_review(cx);
        self.rebuild_rows_in_place();
        cx.notify();
    }
}
