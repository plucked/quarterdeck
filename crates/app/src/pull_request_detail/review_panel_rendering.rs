use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*};
use qd_cache::{NoteDestination, ReviewNote};
use qd_github::{PullRequestReviewState, ReviewEvent};

use super::comment_card_rendering::{
    FILE_COMMENT_DRAFT_TOOLTIP, element_id, render_file_comment_mark,
};
use super::lines_label::note_lines_label;
use super::pull_request_detail::PullRequestDetail;
use crate::controls::{Button, SectionLabel, SegmentedControl, view_option};
use crate::controls::{FilePathLabel, NumberFlow};
use crate::text_area::MarkdownEditor;
use crate::theme;

impl PullRequestDetail {
    /// The review tab: where comments go, what the user wrote, and
    /// submitting it to GitHub or copying it for an agent.
    pub(super) fn render_review_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let destination = self.active_destination();
        let picker_open =
            destination == NoteDestination::Local && self.review().claude_picker.is_some();
        let body = match destination {
            NoteDestination::GitHub => self.render_github_review(cx),
            NoteDestination::Local => self.render_local_review(cx),
        };
        div()
            .id("review-panel")
            .flex_1()
            .min_h_0()
            .when(picker_open, gpui::Styled::overflow_hidden)
            .when(
                !picker_open,
                gpui::StatefulInteractiveElement::overflow_y_scroll,
            )
            .flex()
            .flex_col()
            .gap_4()
            .px_3()
            .pt_2()
            .pb_4()
            .when(!self.can_review_on_github(), |panel| {
                panel.child(muted_line(
                    "Combined reviews are local: GitHub has no place for comments across layers.",
                ))
            })
            .children(
                self.review()
                    .status
                    .render()
                    .map(|status| div().flex_none().child(status)),
            )
            .children(
                cx.global::<crate::ui_state::UiStateRecorder>()
                    .review_save_error
                    .as_ref()
                    .map(|e| {
                        div()
                            .text_color(theme::danger())
                            .child(format!("Draft changes are unsaved. Retrying: {e}"))
                    }),
            )
            .child(body)
    }

    /// The GitHub review: drafts, a pending review begun in the browser,
    /// the verdict, the summary and the submit button.
    fn render_github_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let comments = &self.review().comments;
        if comments.is_loading_github && comments.github.is_none() {
            return muted_line("Reading the conversations from GitHub…");
        }
        if let Some(error) = &comments.github_error {
            return div()
                .text_xs()
                .text_color(theme::danger())
                .child(format!("GitHub's conversations could not be read: {error}"))
                .into_any_element();
        }
        let Some(state) = &comments.github else {
            return muted_line("GitHub review needs a GitHub token.");
        };
        let drafts: Vec<&ReviewNote> = comments.notes_to(NoteDestination::GitHub).collect();
        let has_pending = state.pending_review_id.is_some();
        let can_submit = comments.can_submit();
        let verdict = self.render_verdict_switch(state, cx);
        let count = drafts.len();
        // While a submission runs the button says so and takes no clicks; nor
        // while a single comment is on its way, which a submission could meet,
        // nor while the conversations are read after an unclear failure.
        let wait = SubmitWait::of(
            self.review().submission.is_some(),
            self.review().single_post.is_some(),
            self.review().failed_submission_check,
        );
        let submit_label = wait.label(count);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(SectionLabel::new(format!("Your drafts ({count})")).compact())
            .child(self.render_note_list(&drafts, "Click + beside a line in the diff to comment on it. Drafts are posted when you submit.", cx))
            .when(has_pending, |panel| {
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(muted_line("You have a pending review on GitHub (begun in the browser). Its comments are submitted with this review."))
                        .child(div().child(
                            Button::new("discard-pending", "Discard pending review")
                                .danger()
                                .on_click(cx.listener(|detail, _, _, cx| detail.discard_pending_review(cx))),
                        )),
                )
            })
            .child(SectionLabel::new("Verdict").compact())
            .child(verdict)
            .children(self.review().summary_editor.clone().map(MarkdownEditor::new))
            .child(
                div().flex().justify_end().child(
                    Button::new("submit-review", submit_label)
                        .primary()
                        .disabled(!can_submit || wait != SubmitWait::None)
                        .on_click(cx.listener(|detail, _, _, cx| detail.submit_review(cx))),
                ),
            )
            .into_any_element()
    }

    /// The verdict of the GitHub review: Comment, Approve or Request
    /// changes; only a line saying so on the viewer's own pull request, which
    /// GitHub lets them only comment on.
    fn render_verdict_switch(
        &self,
        state: &PullRequestReviewState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if state.viewer_is_author {
            return muted_line("Your own pull request: your review can only comment.");
        }
        let event = self.review().comments.summary.event;
        let detail = cx.entity().downgrade();
        let pick = |event| view_option(&detail, event, PullRequestDetail::set_review_event);
        SegmentedControl::new("review-event")
            .option(
                "Comment",
                event == ReviewEvent::Comment,
                pick(ReviewEvent::Comment),
            )
            .option(
                "Approve",
                event == ReviewEvent::Approve,
                pick(ReviewEvent::Approve),
            )
            .option(
                "Request changes",
                event == ReviewEvent::RequestChanges,
                pick(ReviewEvent::RequestChanges),
            )
            .into_any_element()
    }

    /// The local review: notes, copying them or sending them to an active Claude session.
    fn render_local_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let notes: Vec<&ReviewNote> = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .collect();
        let count = notes.len();
        let picker = self.review().claude_picker.clone();
        let sending = picker
            .as_ref()
            .is_some_and(|picker| picker.read(cx).is_sending());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(picker.is_some(), |panel| panel.flex_1().min_h_0())
            .child(div().flex_none().child(SectionLabel::new(format!("Local notes ({count})")).compact()))
            // The note count remains visible; closing sessions restores the full preview.
            .when(picker.is_none(), |panel| panel.child(self.render_note_list(&notes, "Click + beside a line in the diff to note something. Notes stay on this Mac.", cx)))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("clear-local", "Clear all")
                            .danger()
                            .disabled(count == 0)
                            .on_click(cx.listener(|detail, _, _, cx| detail.clear_local_notes(cx))),
                    )
                    .child(
                        Button::new("copy-local", "Copy for agent")
                            .primary()
                            .disabled(count == 0)
                            .on_click(cx.listener(|detail, _, _, cx| detail.copy_local_review(cx))),
                    )
                    .child(
                        Button::new("send-local-to-claude", if picker.is_some() { "Close sessions" } else { "Send to Claude…" })
                            .selected(picker.is_some())
                            .disabled(count == 0 || sending)
                            .on_click(cx.listener(|detail, _, window, cx| detail.toggle_claude_picker(window, cx))),
                    ),
            )
            .when(picker.is_none(), |panel| panel.child(muted_line("Copy includes file paths, line numbers, code and your notes, ready to paste to an agent.")))
            .children(picker)
            .into_any_element()
    }

    /// The notes as a list by file: lines and the note's first line;
    /// clicking jumps to it in the diff, × deletes it.
    fn render_note_list(
        &self,
        notes: &[&ReviewNote],
        empty: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if notes.is_empty() {
            return muted_line(empty);
        }
        let mut list = div().flex().flex_col().gap_1();
        let mut current_path: Option<&str> = None;
        // Headings are keyed by their position: a path can head two groups
        // when a later note on it was appended at the end.
        let mut heading_index: usize = 0;
        for note in notes {
            if current_path != Some(note.path.as_str()) {
                list = list.child(div().pt_1p5().text_xs().child(FilePathLabel::new(
                    ("note-path", heading_index),
                    note.path.clone(),
                )));
                heading_index += 1;
                current_path = Some(&note.path);
            }
            let id = note.id;
            let outdated =
                !note.matches_revision(self.shown_head_sha(), self.shown_base_sha.as_deref());
            let label = note_lines_label(&note.anchor);
            let lines = if outdated {
                format!("Outdated · {label}")
            } else {
                label
            };
            let body = note.body.clone();
            let first_line = note.body.lines().next().unwrap_or_default().to_owned();
            let key = SharedString::from(format!("{id:?}"));
            list = list.child(
                div()
                    .id(element_id("note-row", &key))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::surface())
                    .text_xs()
                    .cursor_pointer()
                    .hover(|style| style.border_color(theme::border_strong()))
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        detail.reveal_note(id, cx);
                    }))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme::subtle())
                            .child(NumberFlow::label(lines)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(first_line))
                    .when(self.review().file_comment_drafts.contains(&id), |row| {
                        row.child(render_file_comment_mark(
                            element_id("note-row-file-comment", &key),
                            FILE_COMMENT_DRAFT_TOOLTIP,
                        ))
                    })
                    .when(outdated, |row| {
                        row.child(
                            Button::new(element_id("copy-outdated", &key), "Copy draft").on_click(
                                cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        body.clone(),
                                    ));
                                }),
                            ),
                        )
                    })
                    .child(
                        div()
                            .id(element_id("note-delete", &key))
                            .flex_none()
                            .text_color(theme::subtle())
                            .hover(|style| style.text_color(theme::danger()))
                            .on_click(cx.listener(move |detail, _, _, cx| {
                                cx.stop_propagation();
                                detail.delete_note(id, cx);
                            }))
                            .child("×"),
                    ),
            );
        }
        list.into_any_element()
    }
}

/// A quiet explanatory line.
fn muted_line(text: &'static str) -> AnyElement {
    div()
        .text_xs()
        .text_color(theme::subtle())
        .child(text)
        .into_any_element()
}

/// What the Submit review button waits for, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubmitWait {
    /// Nothing: it submits on a click.
    None,
    /// The review's submission is running.
    Submitting,
    /// A single comment (Comment now) is on its way.
    CommentPosting,
    /// The conversations are read again after a submission failed unclearly.
    CheckingFailure,
}

impl SubmitWait {
    /// Decides from what is in flight: a running submission first, then a
    /// single comment's post, then the read after an unclear failure.
    fn of(is_submitting: bool, is_posting_single: bool, is_checking_failure: bool) -> Self {
        match (is_submitting, is_posting_single, is_checking_failure) {
            (true, _, _) => Self::Submitting,
            (false, true, _) => Self::CommentPosting,
            (false, false, true) => Self::CheckingFailure,
            (false, false, false) => Self::None,
        }
    }

    /// The button's label: what a click submits (`count` drafts), or why it waits.
    fn label(self, count: usize) -> String {
        match (self, count) {
            (Self::Submitting, _) => "Submitting…".to_owned(),
            (Self::CommentPosting, _) => "Waiting for a comment to post…".to_owned(),
            (Self::CheckingFailure, _) => "Checking what GitHub received…".to_owned(),
            (Self::None, 0) => "Submit review".to_owned(),
            (Self::None, 1) => "Submit review (1 comment)".to_owned(),
            (Self::None, _) => format!("Submit review ({count} comments)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The label says what a click submits, or why the button waits.
    #[test]
    fn submit_label_says_what_or_why_not() {
        let label = |submitting, posting, checking, count| {
            SubmitWait::of(submitting, posting, checking).label(count)
        };
        assert_eq!(label(false, false, false, 0), "Submit review");
        assert_eq!(label(false, false, false, 1), "Submit review (1 comment)");
        assert_eq!(label(false, false, false, 3), "Submit review (3 comments)");
        assert_eq!(
            label(false, true, true, 3),
            "Waiting for a comment to post…"
        );
        assert_eq!(label(true, true, true, 3), "Submitting…");
        assert_eq!(
            label(false, false, true, 3),
            "Checking what GitHub received…"
        );
    }
}
