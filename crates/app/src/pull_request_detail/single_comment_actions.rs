use gpui::{App, Context, EntityId, SharedString, Window};
use qd_cache::{NoteAnchor, NoteDestination, ReviewNote, ReviewScope};
use qd_github::{NewThreadSubject, PullRequestRevision, ThreadLines};

use super::comment_editor::{CommentEditor, EditorTarget};
use super::comment_now::CommentNow;
use super::comment_now_facts::CommentNowFacts;
use super::conversations_read::ConversationsRead;
use super::detail_event::DetailEvent;
use super::failed_post_check::FailedPostCheck;
use super::failure_certainty::FailureCertainty;
use super::github_connection::GitHubConnection;
use super::operation_status::OperationStatus;
use super::post_outcome::PostOutcome;
use super::pull_request_detail::PullRequestDetail;
use super::read_after_failure::ReadAfterFailure;
use super::single_comment::SingleComment;
use super::single_comment_kind::SingleCommentKind;
use super::single_comment_post::SingleCommentPost;
use super::single_post_activity::SinglePostActivity;
use super::single_post_failure::SinglePostFailure;

/// Said in the editor when Comment now is used without a GitHub client.
const NOT_CONNECTED: &str = "GitHub is not connected.";
/// Said when a new comment's lines are not of the shown head and base, the
/// rule a draft must pass at submission too.
const OUTDATED_COMMENT: &str =
    "This comment refers to earlier code. Recreate it on the current diff.";
/// Said when the shown head or base, which a new comment is pinned to, is
/// not known yet.
const COMMITS_LOADING: &str =
    "The pull request's commits are still loading. Try again in a moment.";
/// Said when the pull request's node id is not known: the conversations are not read.
const CONVERSATIONS_NOT_READ: &str = "GitHub's conversations are not read yet.";
/// Said when the files, and with them whose comments these are, are not loaded.
const FILES_NOT_LOADED: &str = "The files are not loaded yet.";
/// The warning an editor shows once a post of it failed unclearly.
pub(super) const MAY_HAVE_BEEN_POSTED: &str =
    "It may have been posted: check the conversation before trying again.";

/// Where the editor a post came from is when GitHub's answer arrives.
enum EditorAtAnswer {
    /// Open, holding the text that was posted.
    Unchanged,
    /// Open, its text changed while the post was on its way.
    Changed,
    /// Closed, replaced by another editor, or gone with its review.
    Gone,
}

impl PullRequestDetail {
    /// The shown files' head and base commits, when both are known.
    pub(super) fn shown_revision(&self) -> Option<PullRequestRevision> {
        Some(PullRequestRevision {
            head_sha: self.shown_head_sha.clone()?,
            base_sha: self.shown_base_sha.clone()?,
        })
    }

    /// Whether the open editor offers Comment now / Reply now, and how it stands.
    pub(super) fn comment_now(&self, cx: &App) -> CommentNow {
        let Some(editor) = self.review().editor.as_ref() else {
            return CommentNow::Absent;
        };
        CommentNow::decide(&CommentNowFacts {
            kind: SingleCommentKind::of(&editor.target),
            destination: self.editor_destination(&editor.target),
            target: self.target(),
            connection: GitHubConnection::of(&self.services().github),
            conversations: ConversationsRead::of(&self.review().comments),
            is_empty: editor.text.read(cx).text().trim().is_empty(),
            posting: self.single_post_activity(),
            is_submitting: self.review().submission.is_some(),
            is_checking_failed_post: self.review().failed_post_check.is_some(),
        })
    }

    /// Whether a single comment is being posted, seen from the open editor.
    pub(super) fn single_post_activity(&self) -> SinglePostActivity {
        let Some(post) = &self.review().single_post else {
            return SinglePostActivity::Idle;
        };
        let is_open_editor = self
            .review()
            .editor
            .as_ref()
            .is_some_and(|editor| editor.text.entity_id() == post.editor);
        if is_open_editor {
            SinglePostActivity::ThisEditor
        } else {
            SinglePostActivity::AnotherEditor
        }
    }

    /// Posts the open editor's comment or reply to GitHub right away
    /// (Comment now / Reply now, ⇧⌘↩), outside the drafted review: nothing
    /// is added to the notes and the drafts stay as they are. Does nothing
    /// unless the action is offered and usable. Why it cannot go shows in
    /// the editor, which keeps its text; the answer is taken in by
    /// `finish_single_post`.
    pub(super) fn post_comment_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comment_now(cx) != CommentNow::Ready {
            return;
        }
        let Some(editor) = self.review().editor.as_ref() else {
            return;
        };
        let Some(kind) = SingleCommentKind::of(&editor.target) else {
            return;
        };
        let editor_id = editor.text.entity_id();

        // What to send and what to keep should it fail, or why it cannot go.
        let refuse = |detail: &mut Self, reason: SharedString, cx: &mut Context<Self>| {
            let failure = SinglePostFailure::NotSent(reason);
            detail.show_post_failure(&failure, kind, editor_id, cx);
        };
        let Ok(client) = self.services().github.clone() else {
            refuse(self, NOT_CONNECTED.into(), cx);
            return;
        };
        let (Some(draft), Some(pull_request_number)) = (
            self.draft_of(editor, cx),
            self.pull_request().map(|shown| shown.number),
        ) else {
            refuse(self, FILES_NOT_LOADED.into(), cx);
            return;
        };
        let comment = match self.single_comment_of(editor, &draft) {
            Ok(comment) => comment,
            Err(reason) => {
                refuse(self, reason, cx);
                return;
            }
        };

        // Send it off the main thread in a slot of its own; the editor keeps
        // its text meanwhile, and what it said about an earlier try goes.
        self.set_post_outcome(None);
        if let Some(editor) = &mut self.review_mut().editor {
            editor.may_have_been_posted = false;
        }
        let task = cx.spawn_in(window, async move |detail, cx| {
            let posted = cx
                .background_executor()
                .spawn(async move { comment.post(&client) })
                .await;
            detail
                .update_in(cx, |detail, window, cx| {
                    detail.finish_single_post(posted, window, cx);
                })
                .ok();
        });
        self.review_mut().single_post = Some(SingleCommentPost {
            editor: editor_id,
            scope: draft.scope.clone(),
            revision: self.shown_revision(),
            pull_request_number,
            kind,
            draft,
            task,
        });
        self.remeasure_editor_row();
        cx.notify();
    }

    /// The GitHub draft ⌘↩ would make of `editor`'s text; `None` for an
    /// edit, or while no scope is loaded.
    fn draft_of(&self, editor: &CommentEditor, cx: &App) -> Option<ReviewNote> {
        let body = editor.text.read(cx).text().trim().to_owned();
        match &editor.target {
            EditorTarget::NewComment {
                path,
                side,
                line,
                start_line,
                ..
            } => self.new_note(
                path.clone(),
                NoteAnchor::Line {
                    side: *side,
                    line: *line,
                    start_line: *start_line,
                },
                NoteDestination::GitHub,
                body,
            ),
            EditorTarget::Reply { thread_id, path } => self.new_note(
                path.clone(),
                NoteAnchor::Reply {
                    thread_id: thread_id.clone(),
                },
                NoteDestination::GitHub,
                body,
            ),
            EditorTarget::EditNote(_) | EditorTarget::EditGitHubComment { .. } => None,
        }
    }

    /// What posts `draft`, written in `editor`, right away, or why it cannot:
    /// the pull request's node id is needed (the conversations read), and a
    /// new conversation is pinned to the shown head.
    fn single_comment_of(
        &self,
        editor: &CommentEditor,
        draft: &ReviewNote,
    ) -> Result<SingleComment, SharedString> {
        let Some(state) = self.review().comments.github.as_ref() else {
            return Err(CONVERSATIONS_NOT_READ.into());
        };
        let pull_request_node_id = state.pull_request_node_id.clone();
        match &draft.anchor {
            NoteAnchor::Line {
                side,
                line,
                start_line,
            } => {
                let head_sha = self.pinned_head(editor)?;
                let lines = ThreadLines {
                    side: *side,
                    line: *line,
                    start_line: *start_line,
                };
                // On the lines inside the patch, else on the file, linking them.
                let placement = self
                    .file_comment_links()
                    .and_then(|links| editor.target.github_placement(self.loaded_files(), &links))
                    .ok_or(FILES_NOT_LOADED)?;
                let thread = placement.thread(&draft.path, lines, &draft.body)?;
                match thread.subject {
                    NewThreadSubject::Lines(lines) => Ok(SingleComment::Thread {
                        pull_request_node_id,
                        head_sha,
                        path: thread.path,
                        lines,
                        body: thread.body,
                    }),
                    NewThreadSubject::File => {
                        let pull_request = self.pull_request().ok_or(FILES_NOT_LOADED)?;
                        Ok(SingleComment::FileComment {
                            pull_request_node_id,
                            repo: pull_request.repo.clone(),
                            number: pull_request.number,
                            head_sha,
                            path: thread.path,
                            body: thread.body,
                        })
                    }
                }
            }
            NoteAnchor::Reply { thread_id } => Ok(SingleComment::Reply {
                pull_request_node_id,
                thread_id: thread_id.clone(),
                body: draft.body.clone(),
            }),
        }
    }

    /// The head a new conversation written in `editor` is pinned to. Its
    /// lines must be of the shown head and base, as a draft's must be when
    /// the review is submitted: both known, and those the editor opened on.
    fn pinned_head(&self, editor: &CommentEditor) -> Result<String, SharedString> {
        let (Some(shown), Some(opened_on)) = (self.shown_revision(), editor.opened_on.as_ref())
        else {
            return Err(COMMITS_LOADING.into());
        };
        if shown == *opened_on {
            Ok(shown.head_sha)
        } else {
            Err(OUTDATED_COMMENT.into())
        }
    }

    /// Takes in GitHub's answer to a single comment or reply.
    ///
    /// Posted, its editor closes if it still holds the posted text; one
    /// whose text changed meanwhile stays open and says it was posted; a
    /// closed one needs nothing. Failed with the editor open, it says why
    /// (`show_post_failure`). Failed with the editor gone, the comment is
    /// kept as the GitHub draft ⌘↩ would have made, in its own pull request,
    /// and the status line of whatever shows says so, warning to check the
    /// conversation before submitting when GitHub may have taken it. The
    /// conversations are read again only while its review shows, and a post
    /// tells the queue its pull request changed.
    fn finish_single_post(
        &mut self,
        posted: Result<(), SinglePostFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The slot empties; its task ends here, so let go of the handle without cancelling it.
        let Some(post) = self.review_mut().single_post.take() else {
            return;
        };
        let is_for_shown = post.is_for(self.review_scope(), self.shown_revision().as_ref());
        let SingleCommentPost {
            editor,
            scope,
            pull_request_number,
            kind,
            draft,
            task,
            ..
        } = post;
        task.detach();

        // Close, keep or explain the editor, or keep the comment as a draft.
        let is_posted = posted.is_ok();
        match (posted, self.editor_at_answer(editor, &draft.body, cx)) {
            (Ok(()), EditorAtAnswer::Unchanged) => {
                self.load_github_review(cx);
                self.close_editor(window, cx);
            }
            (Ok(()), EditorAtAnswer::Changed) => {
                self.load_github_review(cx);
                self.set_post_outcome(Some(PostOutcome::PostedKeepingChanges));
            }
            (Ok(()), EditorAtAnswer::Gone) => {
                if is_for_shown {
                    self.load_github_review(cx);
                }
            }
            (Err(failure), EditorAtAnswer::Unchanged | EditorAtAnswer::Changed) => {
                self.show_post_failure(&failure, kind, editor, cx);
            }
            (Err(failure), EditorAtAnswer::Gone) => {
                self.keep_unposted_draft(draft, cx);
                self.review_mut().status = OperationStatus::Failed(
                    unposted_draft_status(pull_request_number, kind, &failure).into(),
                );
                if is_for_shown {
                    self.read_after_failure(&failure, None, cx);
                }
            }
        }

        // The queue reads the pull request again: the viewer's review on it changed.
        if is_posted && let ReviewScope::PullRequest(pull_request_id) = scope {
            cx.emit(DetailEvent::PullRequestChanged(pull_request_id));
        }
        self.remeasure_editor_row();
        cx.notify();
    }

    /// Where the editor identified by `editor` is now: open with `body`
    /// (trimmed), open with another text, or gone.
    fn editor_at_answer(&self, editor: EntityId, body: &str, cx: &App) -> EditorAtAnswer {
        let Some(open) = self
            .review()
            .editor
            .as_ref()
            .filter(|open| open.text.entity_id() == editor)
        else {
            return EditorAtAnswer::Gone;
        };
        if open.text.read(cx).text().trim() == body {
            EditorAtAnswer::Unchanged
        } else {
            EditorAtAnswer::Changed
        }
    }

    /// Shows in the open editor `editor` why its post of `kind` failed. An
    /// unclear failure also warns at once that it may have been posted (a
    /// warning about GitHub, which typing keeps). Then the conversations are
    /// read again as `read_after_failure` says.
    fn show_post_failure(
        &mut self,
        failure: &SinglePostFailure,
        kind: SingleCommentKind,
        editor: EntityId,
        cx: &mut Context<Self>,
    ) {
        self.set_post_outcome(Some(PostOutcome::Failed(failure.message(kind))));
        if failure.certainty() == FailureCertainty::MaybePosted
            && let Some(open) = &mut self.review_mut().editor
        {
            open.may_have_been_posted = true;
        }
        self.read_after_failure(failure, Some(editor), cx);
        cx.notify();
    }

    /// Reads the conversations again after `failure` (of the open editor
    /// `editor`, if it was open), as `ReadAfterFailure::decide` says: gated
    /// on the read, plainly, or not at all.
    fn read_after_failure(
        &mut self,
        failure: &SinglePostFailure,
        editor: Option<EntityId>,
        cx: &mut Context<Self>,
    ) {
        match ReadAfterFailure::decide(failure) {
            ReadAfterFailure::Gated => self.check_after_unclear_failure(editor, cx),
            ReadAfterFailure::Plain => {
                self.load_github_review(cx);
            }
            ReadAfterFailure::Nothing => {}
        }
    }

    /// Reads the conversations again after an unclear failure (of the open
    /// editor `editor`, if it was open) and holds Comment now until that read
    /// ends: GitHub may have taken the comment, and the read shows it.
    fn check_after_unclear_failure(&mut self, editor: Option<EntityId>, cx: &mut Context<Self>) {
        if self.load_github_review(cx) {
            self.review_mut().failed_post_check = Some(FailedPostCheck { editor });
        }
    }

    /// Ends the check after an unclear failure once the conversations were
    /// read again (`is_read`) or could not be; then the editor the failure
    /// came from warns that it may have been posted, whatever it shows now.
    pub(super) fn finish_failed_post_check(&mut self, is_read: bool) {
        let Some(check) = self.review_mut().failed_post_check.take() else {
            return;
        };
        if is_read {
            return;
        }
        if let Some(open) = &mut self.review_mut().editor
            && Some(open.text.entity_id()) == check.editor
        {
            open.may_have_been_posted = true;
        }
    }

    /// Keeps a comment that could not be posted as the GitHub draft ⌘↩
    /// would have made, in its own pull request. Saved at once; shown at once
    /// when that review shows, else held until a load of it lands (one
    /// running now may have read its notes before the draft was saved).
    fn keep_unposted_draft(&mut self, draft: ReviewNote, cx: &mut Context<Self>) {
        let is_shown = self.review_scope() == Some(&draft.scope);
        let file = is_shown.then(|| self.file_of_path(&draft.path)).flatten();
        if !is_shown {
            self.review_mut().held_drafts.push(draft.clone());
        }
        self.put_note(draft, cx);
        self.refresh_comment_files(&[file]);
    }

    /// Adds to the loaded notes the held drafts of the loaded scope that
    /// the load did not read itself; held drafts of other scopes wait on.
    pub(super) fn merge_held_drafts(&mut self) {
        let Some(scope) = self.review_scope().cloned() else {
            return;
        };
        let held = std::mem::take(&mut self.review_mut().held_drafts);
        let (landed, waiting): (Vec<ReviewNote>, Vec<ReviewNote>) =
            held.into_iter().partition(|draft| draft.scope == scope);
        self.review_mut().held_drafts = waiting;
        let notes = &mut self.review_mut().comments.notes;
        for draft in landed {
            if !notes.iter().any(|note| note.id == draft.id) {
                notes.push(draft);
            }
        }
    }

    /// Sets what the open editor says about Comment now, and lets its row
    /// be measured again, since the line can wrap differently.
    pub(super) fn set_post_outcome(&mut self, outcome: Option<PostOutcome>) {
        if let Some(editor) = &mut self.review_mut().editor {
            editor.post_outcome = outcome;
        }
        self.remeasure_editor_row();
    }

    /// Drops what the open editor says about Comment now (the next keystroke).
    pub(super) fn clear_post_outcome(&mut self) {
        if let Some(editor) = &mut self.review_mut().editor {
            editor.post_outcome = None;
        }
    }
}

/// The status line for a comment of `kind` on pull request
/// `pull_request_number` whose post failed after its editor was gone, kept
/// as a draft: a clear refusal says it was not posted; an unclear failure
/// says it may have been, and to check before the draft goes out with the
/// review.
fn unposted_draft_status(
    pull_request_number: u64,
    kind: SingleCommentKind,
    failure: &SinglePostFailure,
) -> String {
    let noun = kind.noun();
    let message = failure.message(kind);
    match failure.certainty() {
        FailureCertainty::NotPosted => {
            format!("#{pull_request_number}: {noun} not posted, kept as a draft: {message}")
        }
        FailureCertainty::MaybePosted => format!(
            "#{pull_request_number}: {noun} may not have been posted; kept as a draft. Check the conversation before submitting: {message}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Task, VisualTestContext};
    use qd_cache::{NoteDestination, ReviewScope, UiStateStore};
    use qd_github::{GitHubError, LineSide, PullRequestReviewState};

    use super::*;
    use crate::pull_request_detail::comment_now_block::CommentNowBlock;
    use crate::pull_request_detail::comment_range::CommentRange;
    use crate::pull_request_detail::post_report::PostReport;
    use crate::pull_request_detail::tests::cached_review::pull_request;
    use crate::pull_request_detail::tests::comment_now::{
        COMFORTABLE_WINDOW, Conversations, OpenComposer, editor_state, open_composer,
    };
    use crate::ui_state::UiStateRecorder;

    /// GitHub refusing a request, as the answer to a post.
    fn refused() -> SinglePostFailure {
        SinglePostFailure::GitHub(GitHubError::Api {
            status: 422,
            body: r#"{"message":"Pull request review thread line must be part of the diff"}"#
                .into(),
        })
    }

    /// A request given up after its time: GitHub may have taken it.
    fn timed_out() -> SinglePostFailure {
        SinglePostFailure::GitHub(GitHubError::Http(ureq::Error::Timeout(
            ureq::Timeout::Global,
        )))
    }

    /// The status line of the review that shows.
    fn status(pane: &gpui::Entity<PullRequestDetail>, visual: &mut VisualTestContext) -> String {
        visual.update(|_, app| match &pane.read(app).review().status {
            OperationStatus::Failed(message) => message.to_string(),
            other => format!("{other:?}"),
        })
    }

    /// The notes the shown review holds: destination and body.
    fn shown_notes(
        pane: &gpui::Entity<PullRequestDetail>,
        visual: &mut VisualTestContext,
    ) -> Vec<(NoteDestination, String)> {
        visual.update(|_, app| {
            pane.read(app)
                .review()
                .comments
                .notes
                .iter()
                .map(|note| (note.destination, note.body.clone()))
                .collect()
        })
    }

    /// Puts a post of the open editor's text in flight, for the review
    /// showing now, as `post_comment_now` does, without sending anything.
    fn post_in_flight(pane: &gpui::Entity<PullRequestDetail>, visual: &mut VisualTestContext) {
        visual.update(|_, app| {
            pane.update(app, |detail, cx| {
                let editor = detail.review().editor.as_ref().unwrap();
                let draft = detail.draft_of(editor, cx).unwrap();
                let post = SingleCommentPost {
                    editor: editor.text.entity_id(),
                    scope: draft.scope.clone(),
                    revision: detail.shown_revision(),
                    pull_request_number: 1,
                    kind: SingleCommentKind::of(&editor.target).unwrap(),
                    draft,
                    task: Task::ready(()),
                };
                detail.review_mut().single_post = Some(post);
            });
        });
    }

    /// Hands `posted` to the pane as GitHub's answer.
    fn answer(
        pane: &gpui::Entity<PullRequestDetail>,
        visual: &mut VisualTestContext,
        posted: Result<(), SinglePostFailure>,
    ) {
        visual.update(|window, app| {
            pane.update(app, |detail, cx| {
                detail.finish_single_post(posted, window, cx);
            });
        });
        visual.run_until_parked();
    }

    /// Opens the new-comment composer on new line `line` of the file.
    fn open_on_line(
        pane: &gpui::Entity<PullRequestDetail>,
        visual: &mut VisualTestContext,
        line: u32,
    ) {
        visual.update(|window, app| {
            pane.update(app, |detail, cx| {
                detail.open_range_composer(
                    CommentRange::ending_at(0, LineSide::New, line, None),
                    window,
                    cx,
                );
            });
        });
        visual.run_until_parked();
    }

    /// Types `text` into the open editor.
    fn type_text(visual: &mut VisualTestContext, text: &str) {
        visual.simulate_input(text);
        visual.run_until_parked();
    }

    /// While the editor's text is being posted, both actions wait: ⌘↩ adds
    /// no draft and ⇧⌘↩ starts no second post; the button says Posting.
    #[gpui::test]
    fn a_post_in_flight_holds_both_actions(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        let now = visual.update(|_, app| pane.read(app).comment_now(app));
        assert_eq!(now, CommentNow::Posting);
        visual.simulate_keystrokes("cmd-enter cmd-shift-enter");
        visual.run_until_parked();
        assert_eq!(
            editor_state(&pane, visual),
            Some(("Ship it".to_owned(), None))
        );
        assert_eq!(shown_notes(&pane, visual), []);
    }

    /// GitHub taking it closes the editor that still holds the posted text,
    /// empties the slot, keeps nothing as a draft and tells the queue.
    #[gpui::test]
    fn success_closes_the_editor_and_tells_the_queue(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        let events = Rc::new(RefCell::new(Vec::new()));
        let _subscription = visual.update(|_, app| {
            let events = events.clone();
            app.subscribe(&pane, move |_, event: &DetailEvent, _| {
                if let DetailEvent::PullRequestChanged(id) = event {
                    events.borrow_mut().push(*id);
                }
            })
        });
        post_in_flight(&pane, visual);
        answer(&pane, visual, Ok(()));
        assert_eq!(editor_state(&pane, visual), None);
        let is_posting = visual.update(|_, app| pane.read(app).review().single_post.is_some());
        assert!(!is_posting);
        assert_eq!(shown_notes(&pane, visual), []);
        assert_eq!(*events.borrow(), [1]);
    }

    /// Text changed while the post was on its way stays: the editor remains
    /// open with it and says the comment was posted.
    #[gpui::test]
    fn success_keeps_text_typed_while_posting(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        type_text(visual, " soon");
        answer(&pane, visual, Ok(()));
        assert_eq!(
            editor_state(&pane, visual),
            Some((
                "Ship it soon".to_owned(),
                Some("Posted. Your later changes are still here.".to_owned())
            ))
        );
        let now = visual.update(|_, app| pane.read(app).comment_now(app));
        assert_eq!(now, CommentNow::Ready);
    }

    /// The editor's text and what its line reports about Comment now.
    fn report(
        pane: &gpui::Entity<PullRequestDetail>,
        visual: &mut VisualTestContext,
    ) -> (String, Option<String>) {
        visual.update(|_, app| {
            let detail = pane.read(app);
            let editor = detail.review().editor.as_ref().unwrap();
            let report = PostReport::of(
                editor.post_outcome.as_ref(),
                editor.may_have_been_posted,
                detail.comment_now(app),
                SingleCommentKind::Comment,
            );
            (
                editor.text.read(app).text().to_owned(),
                report.map(|report| report.text),
            )
        })
    }

    /// Marks the re-read an unclear failure starts as running, as
    /// `load_github_review` does with a client (the offline test client
    /// reads nothing), for the open editor.
    fn start_check(pane: &gpui::Entity<PullRequestDetail>, visual: &mut VisualTestContext) {
        visual.update(|_, app| {
            pane.update(app, |detail, _| {
                let editor = detail
                    .review()
                    .editor
                    .as_ref()
                    .map(|open| open.text.entity_id());
                detail.review_mut().failed_post_check = Some(FailedPostCheck { editor });
            });
        });
    }

    /// Ends the re-read with `read`, through the same completion a real read runs.
    fn end_read(
        pane: &gpui::Entity<PullRequestDetail>,
        visual: &mut VisualTestContext,
        read: Result<PullRequestReviewState, GitHubError>,
    ) {
        visual
            .update(|_, app| pane.update(app, |detail, cx| detail.take_in_review_state(read, cx)));
        visual.run_until_parked();
    }

    /// A conversations read as the fixture has it: no pending review.
    fn read_state() -> PullRequestReviewState {
        PullRequestReviewState {
            pull_request_node_id: "PR_node".into(),
            viewer_login: "octocat".into(),
            viewer_is_author: false,
            pending_review_id: None,
            pending_review_commit: None,
            threads: vec![],
        }
    }

    /// A clear refusal says why and nothing more: no warning, no wait.
    #[gpui::test]
    fn a_refusal_says_why_without_a_warning(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        answer(&pane, visual, Err(refused()));
        let (text, line) = report(&pane, visual);
        assert_eq!(text, "Ship it");
        let line = line.unwrap();
        assert!(line.contains("must be part of the diff"));
        assert!(!line.contains(MAY_HAVE_BEEN_POSTED));
        let now = visual.update(|_, app| pane.read(app).comment_now(app));
        assert_eq!(now, CommentNow::Ready);
    }

    /// An unclear failure warns at once that it may have been posted. While
    /// the conversations are read again, Comment now waits and the line says
    /// so; typing meanwhile clears the reason but not the warning, and a
    /// failed read leaves the warning (Comment now free again).
    #[gpui::test]
    fn an_unclear_failure_warns_and_waits_for_the_read(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        let comment_now = |visual: &mut VisualTestContext| {
            visual.update(|_, app| pane.read(app).comment_now(app))
        };

        // The failure: reason and warning at once; the check holds Comment now.
        post_in_flight(&pane, visual);
        answer(&pane, visual, Err(timed_out()));
        start_check(&pane, visual);
        let (_, line) = report(&pane, visual);
        let line = line.unwrap();
        assert!(line.contains("timeout"), "{line}");
        assert!(line.contains(MAY_HAVE_BEEN_POSTED), "{line}");
        assert!(
            line.ends_with("Checking whether GitHub received it…"),
            "{line}"
        );
        assert_eq!(
            comment_now(visual),
            CommentNow::Blocked(CommentNowBlock::CheckingFailedPost)
        );
        visual.simulate_keystrokes("cmd-shift-enter");
        visual.run_until_parked();
        let is_posting = visual.update(|_, app| pane.read(app).review().single_post.is_some());
        assert!(!is_posting);

        // Typing clears the reason, not the warning.
        type_text(visual, "!");
        let (text, line) = report(&pane, visual);
        assert_eq!(text, "Ship it!");
        assert_eq!(
            line.as_deref(),
            Some(format!("{MAY_HAVE_BEEN_POSTED} Checking whether GitHub received it…").as_str())
        );

        // A failed read ends the check; the warning stays.
        end_read(
            &pane,
            visual,
            Err(GitHubError::Http(ureq::Error::ConnectionFailed)),
        );
        assert_eq!(comment_now(visual), CommentNow::Ready);
        let (_, line) = report(&pane, visual);
        assert_eq!(line.as_deref(), Some(MAY_HAVE_BEEN_POSTED));
    }

    /// The read's completion ends the check, telling it whether the read
    /// worked: a successful read adds no warning, a failed one warns the
    /// editor the failure came from even when it said nothing more.
    #[gpui::test]
    fn the_read_ends_the_check_and_says_whether_it_worked(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        let check_and_warning = |visual: &mut VisualTestContext| {
            visual.update(|_, app| {
                let detail = pane.read(app);
                (
                    detail.review().failed_post_check.is_some(),
                    detail
                        .review()
                        .editor
                        .as_ref()
                        .unwrap()
                        .may_have_been_posted,
                )
            })
        };
        start_check(&pane, visual);
        end_read(&pane, visual, Ok(read_state()));
        assert_eq!(check_and_warning(visual), (false, false));

        start_check(&pane, visual);
        assert_eq!(check_and_warning(visual), (true, false));
        end_read(
            &pane,
            visual,
            Err(GitHubError::Api {
                status: 502,
                body: "bad gateway".into(),
            }),
        );
        assert_eq!(check_and_warning(visual), (false, true));
    }

    /// Cancelled with Esc while posting, a failed comment is kept as a GitHub
    /// draft with its text, and the status line says so.
    #[gpui::test]
    fn failure_after_esc_keeps_a_draft(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        assert_eq!(editor_state(&pane, visual), None);
        answer(&pane, visual, Err(refused()));
        assert_eq!(
            shown_notes(&pane, visual),
            [(NoteDestination::GitHub, "Ship it".to_owned())]
        );
        let status = status(&pane, visual);
        assert!(
            status.starts_with("#1: comment not posted, kept as a draft: "),
            "{status}"
        );
    }

    /// With another composer opened meanwhile, a failed comment is kept as a
    /// draft and the new editor is left as it is.
    #[gpui::test]
    fn failure_after_another_composer_keeps_a_draft(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        open_on_line(&pane, visual, 1);
        type_text(visual, "Another thought");
        answer(&pane, visual, Err(refused()));
        assert_eq!(
            editor_state(&pane, visual),
            Some(("Another thought".to_owned(), None))
        );
        assert_eq!(
            shown_notes(&pane, visual),
            [(NoteDestination::GitHub, "Ship it".to_owned())]
        );
        assert!(status(&pane, visual).starts_with("#1: comment not posted, kept as a draft: "));
    }

    /// After a switch to another pull request, a success keeps nothing and
    /// says nothing in the review that shows now.
    #[gpui::test]
    fn success_after_switching_keeps_nothing(cx: &mut gpui::TestAppContext) {
        let OpenComposer {
            pane,
            visual,
            directory,
        } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        visual.update(|_, app| {
            pane.update(app, |detail, _| {
                detail.pull_request = Some(pull_request(2, "version"));
                detail.viewed_scope = Some(ReviewScope::PullRequest(2));
                detail.reset_review();
            });
        });
        answer(&pane, visual, Ok(()));
        assert_eq!(shown_notes(&pane, visual), []);
        assert_eq!(status(&pane, visual), "Idle");
        visual.update(|_, app| app.global_mut::<UiStateRecorder>().flush_on_quit());
        let drafts = UiStateStore::open(&directory.path().join("cache"))
            .unwrap()
            .review_notes(&ReviewScope::PullRequest(1), NoteDestination::GitHub)
            .unwrap();
        assert_eq!(drafts.len(), 0);
    }

    /// After a switch to another pull request, a failed comment is kept as a
    /// draft of its own pull request (stored, not shown here), and the shown
    /// review's status line names it.
    #[gpui::test]
    fn failure_after_switching_keeps_a_draft_of_its_pull_request(cx: &mut gpui::TestAppContext) {
        let OpenComposer {
            pane,
            visual,
            directory,
        } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);

        // Another pull request shows, as a file load starts it.
        visual.update(|_, app| {
            pane.update(app, |detail, _| {
                detail.pull_request = Some(pull_request(2, "version"));
                detail.viewed_scope = Some(ReviewScope::PullRequest(2));
                detail.reset_review();
            });
        });
        answer(&pane, visual, Err(refused()));
        assert_eq!(shown_notes(&pane, visual), []);
        assert!(status(&pane, visual).starts_with("#1: comment not posted, kept as a draft: "));

        // The draft is stored for pull request 1, with its lines.
        visual.update(|_, app| app.global_mut::<UiStateRecorder>().flush_on_quit());
        let drafts = UiStateStore::open(&directory.path().join("cache"))
            .unwrap()
            .review_notes(&ReviewScope::PullRequest(1), NoteDestination::GitHub)
            .unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].body, "Ship it");
        assert_eq!(
            drafts[0].anchor,
            NoteAnchor::Line {
                side: LineSide::New,
                line: 2,
                start_line: None
            }
        );
    }

    /// A new comment whose editor opened on another revision than the shown
    /// one is refused before anything is sent; with the commits not known
    /// yet the refusal says they are loading.
    #[gpui::test]
    fn comment_needs_the_revision_it_was_written_on(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        let refusal_at = |visual: &mut VisualTestContext, head: Option<&str>| {
            visual.update(|_, app| {
                pane.update(app, |detail, cx| {
                    detail.shown_head_sha = head.map(str::to_owned);
                    let editor = detail.review().editor.as_ref().unwrap();
                    let draft = detail.draft_of(editor, cx).unwrap();
                    detail.single_comment_of(editor, &draft)
                })
            })
        };
        assert_eq!(
            refusal_at(visual, Some("newer")),
            Err(OUTDATED_COMMENT.into())
        );
        assert_eq!(refusal_at(visual, None), Err(COMMITS_LOADING.into()));
        assert!(matches!(
            refusal_at(visual, Some("head")),
            Ok(SingleComment::Thread { head_sha, .. }) if head_sha == "head"
        ));
    }

    /// A reply editor posts a reply to its conversation, of the pull
    /// request's node, with the trimmed text.
    #[gpui::test]
    fn reply_editor_posts_a_reply(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "",
        );
        visual.update(|window, app| {
            pane.update(app, |detail, cx| {
                detail.open_editor(
                    EditorTarget::Reply {
                        thread_id: "THREAD_1".into(),
                        path: "src/widgets/gadget.rs".into(),
                    },
                    "  Agreed.  ",
                    window,
                    cx,
                );
            });
        });
        let comment = visual.update(|_, app| {
            pane.update(app, |detail, cx| {
                let editor = detail.review().editor.as_ref().unwrap();
                let draft = detail.draft_of(editor, cx).unwrap();
                detail.single_comment_of(editor, &draft)
            })
        });
        assert_eq!(
            comment,
            Ok(SingleComment::Reply {
                pull_request_node_id: "PR_node".into(),
                thread_id: "THREAD_1".into(),
                body: "Agreed.".into(),
            })
        );
    }

    /// With the editor gone, the status line of a clear refusal says the
    /// comment was not posted; of an unclear failure, that it may have been
    /// and to check before submitting.
    #[test]
    fn status_wording_follows_the_certainty() {
        assert_eq!(
            unposted_draft_status(7, SingleCommentKind::Comment, &refused()),
            "#7: comment not posted, kept as a draft: GitHub API returned 422: Pull request review thread line must be part of the diff"
        );
        let unclear = unposted_draft_status(7, SingleCommentKind::Reply, &timed_out());
        assert!(
            unclear.starts_with(
                "#7: reply may not have been posted; kept as a draft. Check the conversation before submitting: "
            ),
            "{unclear}"
        );
    }

    /// Cancelled while posting, an unclear failure's draft says to check
    /// the conversation before submitting.
    #[gpui::test]
    fn unclear_failure_after_esc_warns_in_the_status(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        answer(&pane, visual, Err(timed_out()));
        assert_eq!(
            shown_notes(&pane, visual),
            [(NoteDestination::GitHub, "Ship it".to_owned())]
        );
        assert!(status(&pane, visual).starts_with(
            "#1: comment may not have been posted; kept as a draft. Check the conversation before submitting: "
        ));
    }

    /// A failure arriving while the same pull request loads keeps the draft
    /// until the load lands, then shows it exactly once, whether the load
    /// read it from storage or not.
    #[gpui::test]
    fn failure_during_a_load_shows_the_draft_once_it_lands(cx: &mut gpui::TestAppContext) {
        let OpenComposer {
            pane,
            visual,
            directory,
        } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);

        // A load of the same pull request starts, as `load_changed_files` does.
        visual.update(|_, app| {
            pane.update(app, |detail, _| {
                detail.viewed_scope = None;
                detail.reset_review();
            });
        });
        answer(&pane, visual, Err(refused()));
        assert_eq!(shown_notes(&pane, visual), []);

        // The load lands with the notes it read, as `take_fetched_changes` takes them in.
        visual.update(|_, app| app.global_mut::<UiStateRecorder>().flush_on_quit());
        let stored = UiStateStore::open(&directory.path().join("cache"))
            .unwrap()
            .review_notes(&ReviewScope::PullRequest(1), NoteDestination::GitHub)
            .unwrap();
        assert_eq!(stored.len(), 1);
        for read in [Vec::new(), stored] {
            visual.update(|_, app| {
                pane.update(app, |detail, _| {
                    let held = detail.review().held_drafts.clone();
                    detail.viewed_scope = Some(ReviewScope::PullRequest(1));
                    detail.review_mut().comments.notes = read.clone();
                    detail.merge_held_drafts();
                    // Hold it again for the next way the load can land.
                    detail.review_mut().held_drafts = held;
                });
            });
            assert_eq!(
                shown_notes(&pane, visual),
                [(NoteDestination::GitHub, "Ship it".to_owned())]
            );
        }
    }

    /// A merge keeps drafts of other scopes held for their own load.
    #[gpui::test]
    fn held_drafts_of_other_pull_requests_wait(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        let waiting = visual.update(|_, app| {
            pane.update(app, |detail, cx| {
                let editor = detail.review().editor.as_ref().unwrap();
                let mut other = detail.draft_of(editor, cx).unwrap();
                other.scope = ReviewScope::PullRequest(2);
                detail.review_mut().held_drafts = vec![other];
                detail.merge_held_drafts();
                detail.review().held_drafts.len()
            })
        });
        assert_eq!(waiting, 1);
        assert_eq!(shown_notes(&pane, visual), []);
    }

    /// Submitting while a single comment is on its way is refused with a
    /// status line, and starts nothing.
    #[gpui::test]
    fn submit_waits_for_a_single_post(cx: &mut gpui::TestAppContext) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        let is_submitting = visual.update(|_, app| {
            pane.update(app, |detail, cx| {
                detail.submit_review_with(|_, _, _| panic!("submitted while posting"), cx);
                detail.review().submission.is_some()
            })
        });
        assert!(!is_submitting);
        assert_eq!(
            status(&pane, visual),
            "A comment is still being posted to GitHub. Submit once it is done."
        );
    }

    /// After GitHub refuses a comment because of a pending review it knows
    /// and the app did not, nothing holds Comment now (that the read runs is
    /// `ReadAfterFailure::decide`'s `Plain`, tested beside it; offline it
    /// starts nothing); once a read with the pending review lands, the
    /// decision names it.
    #[gpui::test]
    fn a_refusal_from_github_lets_the_next_read_show_the_pending_review(
        cx: &mut gpui::TestAppContext,
    ) {
        let OpenComposer { pane, visual, .. } = open_composer(
            cx,
            NoteDestination::GitHub,
            Conversations::Read,
            COMFORTABLE_WINDOW,
            "Ship it",
        );
        post_in_flight(&pane, visual);
        let refusal = SinglePostFailure::GitHub(GitHubError::GraphQl {
            message: "One pending review per pull request".into(),
            problems: vec![qd_github::GraphQlProblem {
                kind: Some("UNPROCESSABLE".into()),
                depth: 0,
            }],
            data: qd_github::GraphQlDataShape::Absent,
        });
        answer(&pane, visual, Err(refusal));
        let is_checking =
            visual.update(|_, app| pane.read(app).review().failed_post_check.is_some());
        assert!(!is_checking);

        // The read that follows lands with GitHub's pending review.
        let mut with_pending = read_state();
        with_pending.pending_review_id = Some("REVIEW_1".into());
        with_pending.pending_review_commit = Some("head".into());
        end_read(&pane, visual, Ok(with_pending));
        let now = visual.update(|_, app| pane.read(app).comment_now(app));
        assert_eq!(now, CommentNow::Blocked(CommentNowBlock::PendingReview));
    }

    /// ⌘↩ in an editor whose Comment now may have been posted keeps the
    /// draft and says, in the status line, to check before submitting it;
    /// after a clear refusal it keeps the draft quietly.
    #[gpui::test]
    fn a_draft_kept_after_an_unclear_failure_keeps_the_warning(cx: &mut gpui::TestAppContext) {
        for (failure, warns) in [(timed_out(), true), (refused(), false)] {
            let OpenComposer { pane, visual, .. } = open_composer(
                cx,
                NoteDestination::GitHub,
                Conversations::Read,
                COMFORTABLE_WINDOW,
                "Ship it",
            );
            post_in_flight(&pane, visual);
            answer(&pane, visual, Err(failure));
            visual.simulate_keystrokes("cmd-enter");
            visual.run_until_parked();
            assert_eq!(editor_state(&pane, visual), None);
            assert_eq!(
                shown_notes(&pane, visual),
                [(NoteDestination::GitHub, "Ship it".to_owned())]
            );
            let status = status(&pane, visual);
            if warns {
                assert_eq!(
                    status,
                    "Kept as a draft. Your earlier Comment now may have been posted: check the conversation before submitting."
                );
            } else {
                assert_eq!(status, "Idle");
            }
        }
    }

    /// Comment now on lines beyond the patch takes the file-comment route:
    /// REST's comment on the file, pinned to the shown head, its body the
    /// link to the lines, a blank line and the text; in the patch it stays a
    /// line conversation. A 422 refusal of it posted nothing.
    #[gpui::test]
    fn comment_now_beyond_the_patch_is_a_file_comment(cx: &mut gpui::TestAppContext) {
        use crate::pull_request_detail::tests::cached_review::cached_services;
        use crate::pull_request_detail::tests::comment_anywhere::{HEAD, revealed_fixture};

        let directory = tempfile::tempdir().unwrap();
        let services = cached_services(cx, directory.path());
        let (pane, visual) =
            cx.add_window_view(|_, cx| revealed_fixture(services, NoteDestination::GitHub, cx));
        let comment_on = |visual: &mut VisualTestContext, side, line, start_line| {
            visual.update(|window, app| {
                pane.update(app, |detail, cx| {
                    detail.open_range_composer(
                        CommentRange::ending_at(0, side, line, start_line),
                        window,
                        cx,
                    );
                    let editor = detail.review().editor.as_ref().unwrap();
                    editor
                        .text
                        .clone()
                        .update(cx, |area, cx| area.set_text("Why here?", cx));
                    let editor = detail.review().editor.as_ref().unwrap();
                    let draft = detail.draft_of(editor, cx).unwrap();
                    detail.single_comment_of(editor, &draft)
                })
            })
        };

        // Revealed lines and a range across the former boundary: a file comment.
        assert_eq!(
            comment_on(visual, LineSide::New, 8, Some(5)),
            Ok(SingleComment::FileComment {
                pull_request_node_id: "PR_node".into(),
                repo: pull_request(1, "version").repo,
                number: 1,
                head_sha: HEAD.into(),
                path: "a.txt".into(),
                body: format!(
                    "https://github.com/{}/blob/{HEAD}/a.txt#L5-L8\n\nWhy here?",
                    pull_request(1, "version").repo.full_name()
                ),
            })
        );
        assert!(matches!(
            comment_on(visual, LineSide::Old, 5, None),
            Ok(SingleComment::FileComment { body, .. })
                if body.contains(&format!("/blob/{HEAD}/a.txt#L5\n\n"))
        ));

        // A changed line inside the patch: a line conversation, as before.
        assert!(matches!(
            comment_on(visual, LineSide::New, 2, None),
            Ok(SingleComment::Thread { path, body, .. }) if path == "a.txt" && body == "Why here?"
        ));

        // Without the full head, no link can be written, and it says so.
        visual.update(|_, app| {
            pane.update(app, |detail, _| detail.shown_head_sha = Some("head".into()));
        });
        visual.update(|window, app| {
            pane.update(app, |detail, cx| detail.close_editor(window, cx));
        });
        assert_eq!(
            comment_on(visual, LineSide::New, 5, None),
            Err(crate::pull_request_detail::github_placement::UNLINKABLE.into())
        );

        // REST's 422 refusal of a file comment posted nothing.
        let refusal = SinglePostFailure::GitHub(GitHubError::Api {
            status: 422,
            body: r#"{"message":"Validation Failed"}"#.into(),
        });
        assert_eq!(refusal.certainty(), FailureCertainty::NotPosted);
    }
}
