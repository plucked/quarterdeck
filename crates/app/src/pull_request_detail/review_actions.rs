use std::collections::HashMap;

use qd_cache::NoteDestination;

use super::card_reveal::CardReveal;
use super::changed_files::ChangedFiles;
use super::comment_editor::EditorTarget;
use super::comment_placement::CommentPlacement;
use super::comment_scope::CommentScope;
use super::diff_line_ref::DiffLineRef;
use super::loaded_file::LoadedFile;
use super::operation_status::OperationStatus;
use super::pull_request_detail::PullRequestDetail;
use super::review_comments::ReviewComments;
use super::review_target::ReviewTarget;

impl PullRequestDetail {
    /// Where new comments go now: the chosen destination for a single pull
    /// request; always local for a combined review (GitHub has no place for it).
    pub(super) fn active_destination(&self) -> NoteDestination {
        match self.target() {
            ReviewTarget::Layer => self.review().destination,
            ReviewTarget::Combined(_) | ReviewTarget::AwaitingStack => NoteDestination::Local,
        }
    }

    /// The editor follows its target's destination, including replies opened from the Local panel.
    pub(super) fn editor_destination(&self, target: &EditorTarget) -> NoteDestination {
        match target {
            EditorTarget::NewComment { .. } => self.active_destination(),
            EditorTarget::Reply { .. } | EditorTarget::EditGitHubComment { .. } => {
                NoteDestination::GitHub
            }
            EditorTarget::EditNote(id) => self
                .review()
                .comments
                .note(*id)
                .map_or(NoteDestination::Local, |note| note.destination),
        }
    }

    /// Which comments the diff shows for the shown target.
    fn comment_scope(&self) -> CommentScope {
        match self.target() {
            ReviewTarget::Layer => CommentScope::GitHubAndLocal,
            ReviewTarget::Combined(_) | ReviewTarget::AwaitingStack => CommentScope::LocalOnly,
        }
    }

    /// Recomputes the cards for the active destination, which drafts go to
    /// GitHub as file comments, and where the cards and the composer go;
    /// the row rebuild that follows places them.
    pub(super) fn refresh_comment_layout(&mut self) {
        let composer = match self.review().editor.as_ref().map(|editor| &editor.target) {
            Some(EditorTarget::NewComment {
                file, side, line, ..
            }) => Some(DiffLineRef {
                file: *file,
                side: *side,
                line: *line,
            }),
            Some(_) | None => None,
        };
        let scope = self.comment_scope();
        let file_comment_drafts = self
            .review()
            .comments
            .file_comment_drafts(self.loaded_files());
        let links = self.file_comment_links();
        // The files and the review are separate fields, so both can be borrowed at once.
        let loaded_files = self
            .changed_files
            .as_ref()
            .map_or(&[][..], ChangedFiles::loaded);
        let review = &mut self.review;
        review
            .comments
            .refresh_file_comments(links.as_ref(), loaded_files);
        review.comments.refresh_documents();
        review.cards = review.comments.cards(scope);
        review.file_comment_drafts = file_comment_drafts;
        // Each card's file is looked up by name once, for its place and its Show in file.
        let file_index = file_index_by_name(loaded_files);
        review.placement = CommentPlacement::build(
            &review.cards,
            |path| file_index.get(path).copied(),
            composer,
        );
        review.card_reveals = CardReveal::of_cards(&review.cards, &file_index, loaded_files);
    }

    /// Works out again what Show in file does for each card, after revealed
    /// lines changed what the diff hides.
    pub(super) fn refresh_card_reveals(&mut self) {
        let loaded_files = self
            .changed_files
            .as_ref()
            .map_or(&[][..], ChangedFiles::loaded);
        let file_index = file_index_by_name(loaded_files);
        let review = &mut self.review;
        review.card_reveals = CardReveal::of_cards(&review.cards, &file_index, loaded_files);
    }

    /// Resets the review after changing targets or completing a deferred reload.
    pub(super) fn reset_review(&mut self) {
        let review = self.review_mut();
        review.comments = ReviewComments::default();
        review.editor = None;
        review.load_task = None;
        // The re-read a failed post waited for goes with the review.
        review.failed_post_check = None;
        review.failed_submission_check = false;
        review.action_task = None;
        review.status = OperationStatus::Idle;
        review.claude_picker = None;
        review.copied_link = None;
        review.drop_summary_editor();
    }
}

/// Each loaded file's index by its name.
fn file_index_by_name(files: &[LoadedFile]) -> HashMap<&str, usize> {
    files
        .iter()
        .enumerate()
        .map(|(index, loaded)| (loaded.filename(), index))
        .collect()
}
