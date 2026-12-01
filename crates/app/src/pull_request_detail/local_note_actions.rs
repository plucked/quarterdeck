use gpui::{AppContext, ClipboardItem, Context, Focusable, Window};
use qd_cache::{NoteAnchor, NoteDestination, NoteId, ReviewNote};

use super::comment_card::CommentCard;
use super::detail_mode::DetailMode;
use super::detail_row::DetailRow;
use super::local_review_export::{ReviewExportHeader, local_review_markdown};
use super::operation_status::OperationStatus;
use super::pull_request_detail::PullRequestDetail;
use crate::claude_session_picker::ClaudeSessionPicker;
use crate::display_text::unix_now;
use crate::ui_state::{ReviewChange, UiStateRecorder};

impl PullRequestDetail {
    /// Adds a note of the shown scope and saves it.
    pub(super) fn add_note(
        &mut self,
        path: String,
        anchor: NoteAnchor,
        destination: NoteDestination,
        body: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(note) = self.new_note(path, anchor, destination, body) {
            self.put_note(note, cx);
        }
    }

    /// A new note of the shown scope at the shown revision, with its code
    /// excerpt; `None` while no scope is loaded.
    pub(super) fn new_note(
        &self,
        path: String,
        anchor: NoteAnchor,
        destination: NoteDestination,
        body: String,
    ) -> Option<ReviewNote> {
        let scope = self.review_scope().cloned()?;
        let now = unix_now();
        let excerpt = match &anchor {
            NoteAnchor::Line {
                side,
                line,
                start_line,
            } => self.file_of_path(&path).and_then(|index| {
                super::local_review_export::code_excerpt(
                    &self.loaded_files()[index],
                    *side,
                    start_line.unwrap_or(*line),
                    *line,
                )
            }),
            NoteAnchor::Reply { .. } => None,
        };
        Some(ReviewNote {
            head_sha: self.shown_head_sha.clone(),
            base_sha: self.shown_base_sha.clone(),
            excerpt,
            id: NoteId::generate(),
            destination,
            scope,
            path,
            anchor,
            body,
            created_at: now,
            updated_at: now,
        })
    }

    /// Saves `note`, and shows it when its scope is the shown one (else it
    /// shows once that pull request or range is loaded again); the caller
    /// lays the rows out again.
    pub(super) fn put_note(&mut self, note: ReviewNote, cx: &mut Context<Self>) {
        if self.review_scope() == Some(&note.scope) {
            self.review_mut().comments.notes.push(note.clone());
            self.review_mut().claude_picker = None;
        }
        UiStateRecorder::record_review_change(cx, ReviewChange::PutNote(note));
    }

    /// Deletes one of the user's notes.
    pub(super) fn delete_note(&mut self, id: NoteId, cx: &mut Context<Self>) {
        let file = self
            .review()
            .comments
            .note(id)
            .and_then(|note| self.file_of_path(&note.path));
        self.forget_note(id, cx);
        self.refresh_comment_files(&[file]);
        cx.notify();
    }

    /// Deletes every local note of the shown scope.
    pub(super) fn clear_local_notes(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<NoteId> = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .map(|note| note.id)
            .collect();
        for id in ids {
            self.forget_note(id, cx);
        }
        self.rebuild_rows_in_place();
        cx.notify();
    }

    /// Removes note `id` from the shown notes and from storage; the caller
    /// lays the rows out again.
    pub(super) fn forget_note(&mut self, id: NoteId, cx: &mut Context<Self>) {
        self.review_mut().claude_picker = None;
        self.review_mut()
            .comments
            .notes
            .retain(|note| note.id != id);
        UiStateRecorder::record_review_change(cx, ReviewChange::DeleteNote(id));
    }

    /// Copies the local notes as Markdown for an agent.
    pub(super) fn copy_local_review(&mut self, cx: &mut Context<Self>) {
        let Some(pull_request) = self.pull_request() else {
            return;
        };
        let header = ReviewExportHeader::for_target(pull_request, self.target());
        let notes: Vec<&ReviewNote> = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .collect();
        let count = notes.len();
        let markdown = local_review_markdown(&header, &notes, self.loaded_files());
        cx.write_to_clipboard(ClipboardItem::new_string(markdown));
        let plural = if count == 1 { "" } else { "s" };
        self.review_mut().status =
            OperationStatus::Done(format!("Copied {count} note{plural} for your agent.").into());
        cx.notify();
    }

    /// Finds a note in its guided step before scrolling; ordinary diff browsing keeps its folds.
    pub(super) fn reveal_note(&mut self, id: NoteId, cx: &mut Context<Self>) {
        let card = self
            .review()
            .cards
            .iter()
            .position(|placed| match &placed.card {
                CommentCard::Note(note) => *note == id,
                CommentCard::Thread { replies, .. } => replies.contains(&id),
            });
        let Some(card) = card else {
            return;
        };
        // A guided step contains only its own members; open the note's file before finding its row.
        if self.brief().mode == DetailMode::GuidedReview
            && let Some(file) = self.file_of_path(&self.review().cards[card].path)
        {
            self.open_guided_file(file, cx);
        }
        let row = (0..self.rows().len()).find(|row| {
            matches!(self.rows().get(*row), Some(DetailRow::CommentCard { card: shown, .. }) if shown == card)
        });
        if let Some(row) = row {
            self.scroll_to_row(row.saturating_sub(2));
        }
        cx.notify();
    }
}

impl PullRequestDetail {
    /// Opens a destination picker for the same Markdown used by copy/paste.
    pub(super) fn toggle_claude_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .review()
            .claude_picker
            .as_ref()
            .is_some_and(|picker| picker.read(cx).is_sending())
        {
            return;
        }
        if self.review().claude_picker.is_some() {
            self.review_mut().claude_picker = None;
            cx.notify();
            return;
        }
        let Some(pull_request) = self.pull_request() else {
            return;
        };
        // Capture the same context as copy/paste; edits close this picker.
        let notes: Vec<_> = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .collect();
        if notes.is_empty() {
            return;
        }
        let count = notes.len();
        let header = ReviewExportHeader::for_target(pull_request, self.target());
        let markdown = local_review_markdown(&header, &notes, self.loaded_files());
        let picker = cx.new(|cx| ClaudeSessionPicker::new(markdown, count, cx));
        window.focus(&picker.focus_handle(cx));
        self.review_mut().claude_picker = Some(picker);
        cx.notify();
    }
}
