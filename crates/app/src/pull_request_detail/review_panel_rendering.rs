use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use qd_cache::{NoteAnchor, NoteDestination, ReviewNote};
use qd_github::{LineSide, PullRequestReviewState, ReviewEvent};

use super::comment_card_rendering::{
    FILE_COMMENT_DRAFT_TOOLTIP, element_id, render_file_comment_mark,
};
use super::pull_request_detail::PullRequestDetail;
use crate::controls::{Button, FilePathLabel, NumberFlow, SectionLabel, TextTooltip};
use crate::text_area::MarkdownEditor;
use crate::theme;

impl PullRequestDetail {
    /// `[CHG-004]` Locked-in `RV3 Dense` Review tab: file-grouped `C2 Soft`
    /// note cards with compact 1-line previews, semantic verdicts + tinted
    /// right-aligned Submit button, safer Local actions, and refined Claude picker.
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
            .gap(px(10.))
            .px(px(10.))
            .pt(px(10.))
            .pb(px(14.))
            .when(!self.can_review_on_github(), |panel| {
                panel.child(render_notice_banner(
                    "Combined reviews stay local — GitHub doesn't support cross-layer comments.",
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
                            .flex_none()
                            .text_xs()
                            .text_color(theme::danger())
                            .child(format!("Draft changes are unsaved. Retrying: {e}"))
                    }),
            )
            .child(body)
    }

    /// The GitHub review: file-grouped drafts, pending browser review warning,
    /// semantic verdict pills, summary editor, and tinted Submit button.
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
        let verdict = self.render_verdict_switch(state, cx);
        let count = drafts.len();

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(SectionLabel::new("Draft comments").compact())
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(theme::muted())
                            .child(NumberFlow::label(count.to_string())),
                    ),
            )
            .child(self.render_grouped_note_cards(
                &drafts,
                "No draft comments",
                "Click + beside a line in the diff to add a draft. Everything posts together when you submit.",
                cx,
            ))
            .when(has_pending, |panel| panel.child(Self::render_pending_review_card(cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .when(!state.viewer_is_author, |block| {
                        block.child(SectionLabel::new("Verdict").compact())
                    })
                    .child(verdict)
                    .children(self.review().summary_editor.clone().map(MarkdownEditor::new))
                    .child(self.render_submit_review_row(state, count, cx)),
            )
            .into_any_element()
    }

    /// Pending browser review notice with Discard action.
    fn render_pending_review_card(cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(9.))
            .rounded(px(8.))
            .bg(theme::panel())
            .border_1()
            .border_color(theme::border())
            .child(muted_line("You have a pending review on GitHub (begun in the browser). Its comments are submitted with this review."))
            .child(div().child(
                Button::new("discard-pending", "Discard pending review")
                    .danger()
                    .on_click(cx.listener(|detail, _, _, cx| detail.discard_pending_review(cx))),
            ))
    }

    /// Right-aligned semantic Submit button matching the selected verdict.
    fn render_submit_review_row(
        &self,
        state: &PullRequestReviewState,
        draft_count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let can_submit = self.review().comments.can_submit();
        let wait = SubmitWait::of(
            self.review().submission.is_some(),
            self.review().single_post.is_some(),
            self.review().failed_submission_check,
        );
        let event = if state.viewer_is_author {
            ReviewEvent::Comment
        } else {
            self.review().comments.summary.event
        };
        let submit_label = wait.label_for(event, draft_count);
        let submit_bg = match event {
            ReviewEvent::Approve => theme::success(),
            ReviewEvent::RequestChanges => theme::danger(),
            ReviewEvent::Comment => theme::accent(),
        };
        let submit_disabled = !can_submit || wait != SubmitWait::None;

        div().flex().justify_end().child(
            div()
                .id("submit-review")
                .debug_selector(|| "submit-review".into())
                .h(px(30.))
                .px(px(12.))
                .rounded(px(6.))
                .bg(submit_bg)
                .text_color(theme::on_accent())
                .text_xs()
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .flex()
                .items_center()
                .justify_center()
                .when(submit_disabled, |btn| btn.opacity(0.42))
                .when(!submit_disabled, |btn| {
                    btn.cursor_pointer()
                        .on_click(cx.listener(|detail, _, _, cx| detail.submit_review(cx)))
                })
                .child(submit_label),
        )
    }

    /// Semantic Verdict pills (`Comment | Approve | Changes`) on others' PRs,
    /// or one quiet inline hint on the viewer's own PR.
    fn render_verdict_switch(
        &self,
        state: &PullRequestReviewState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if state.viewer_is_author {
            return render_own_pr_hint();
        }

        let active = self.review().comments.summary.event;
        let options = [
            (
                "verdict-comment",
                "Comment",
                ReviewEvent::Comment,
                theme::accent(),
                theme::pill_active_bg(),
                theme::pill_active_border(),
            ),
            (
                "verdict-approve",
                "Approve",
                ReviewEvent::Approve,
                theme::success(),
                theme::verdict_approve_bg(),
                theme::verdict_approve_border(),
            ),
            (
                "verdict-changes",
                "Changes",
                ReviewEvent::RequestChanges,
                theme::danger(),
                theme::verdict_changes_bg(),
                theme::verdict_changes_border(),
            ),
        ];

        div()
            .id("review-event")
            .flex()
            .items_center()
            .gap(px(4.))
            .children(
                options
                    .into_iter()
                    .map(|(id, label, event, dot_color, active_bg, active_border)| {
                        let is_active = active == event;
                        div()
                            .id(id)
                            .flex_1()
                            .min_w_0()
                            .h(px(28.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.))
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .line_height(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .when(is_active, |opt| {
                                opt.bg(active_bg)
                                    .border_color(active_border)
                                    .text_color(theme::text())
                            })
                            .when(!is_active, |opt| {
                                opt.bg(theme::background())
                                    .border_color(theme::border())
                                    .text_color(theme::muted())
                                    .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                            })
                            .on_click(cx.listener(move |detail, _, _, cx| {
                                detail.set_review_event(event, cx);
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(dot_color),
                            )
                            .child(div().truncate().child(label))
                    }),
            )
            .into_any_element()
    }

    /// Local review: quiet `Clear all` moved into section header, file-grouped
    /// notes, equal-width Copy/Claude action row, and refined session picker.
    fn render_local_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let notes: Vec<&ReviewNote> = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .collect();
        let count = notes.len();
        let picker = self.review().claude_picker.clone();
        let picker_open = picker.is_some();
        let sending = picker
            .as_ref()
            .is_some_and(|picker| picker.read(cx).is_sending());

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .when(picker_open, |panel| panel.flex_1().min_h_0())
            .child(Self::render_local_notes_header(count, cx))
            .when(!picker_open, |panel| {
                panel.child(self.render_grouped_note_cards(
                    &notes,
                    "No local notes yet",
                    "Click + beside any diff line to jot a private note. Notes stay on this Mac.",
                    cx,
                ))
            })
            .child(Self::render_local_action_buttons(count, picker_open, sending, cx))
            .when(!picker_open, |panel| {
                panel.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::subtle())
                        .child("Includes file paths, line numbers, code snippets & notes — ready to paste."),
                )
            })
            .children(picker)
            .into_any_element()
    }

    /// `LOCAL NOTES [N]` section header with right-aligned quiet `Clear all`.
    fn render_local_notes_header(count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_none()
            .h(px(20.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(SectionLabel::new("Local notes").compact())
            .child(
                div()
                    .text_size(px(10.))
                    .line_height(px(14.))
                    .text_color(theme::muted())
                    .child(NumberFlow::label(count.to_string())),
            )
            .child(div().flex_1())
            .when(count > 0, |row| {
                row.child(
                    div()
                        .id("clear-local")
                        .debug_selector(|| "clear-local".into())
                        .h(px(20.))
                        .px(px(6.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::muted())
                        .hover(|s| s.bg(theme::danger_hover_bg()).text_color(theme::danger()))
                        .tooltip(TextTooltip::builder(
                            "Remove all local notes for this pull request",
                        ))
                        .on_click(cx.listener(|detail, _, _, cx| detail.clear_local_notes(cx)))
                        .child("Clear all"),
                )
            })
    }

    /// Equal-width primary `Copy for agent` and secondary `Send to Claude…` row.
    fn render_local_action_buttons(
        count: usize,
        picker_open: bool,
        sending: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .id("copy-local")
                    .debug_selector(|| "copy-local".into())
                    .flex_1()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .bg(theme::accent())
                    .text_color(theme::on_accent())
                    .text_xs()
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(count == 0, |btn| btn.opacity(0.42))
                    .when(count > 0, |btn| {
                        btn.cursor_pointer()
                            .on_click(cx.listener(|detail, _, _, cx| detail.copy_local_review(cx)))
                    })
                    .child("Copy for agent"),
            )
            .child(
                div()
                    .id("send-local-to-claude")
                    .debug_selector(|| "send-local-to-claude".into())
                    .flex_1()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .border_1()
                    .text_xs()
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text())
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(picker_open, |btn| {
                        btn.bg(theme::pill_active_bg())
                            .border_color(theme::pill_active_border())
                    })
                    .when(!picker_open, |btn| {
                        btn.bg(theme::panel()).border_color(theme::border_strong())
                    })
                    .when(count == 0 || sending, |btn| btn.opacity(0.42))
                    .when(count > 0 && !sending, |btn| {
                        btn.cursor_pointer()
                            .when(!picker_open, |b| b.hover(|s| s.bg(theme::hover())))
                            .on_click(cx.listener(|detail, _, window, cx| {
                                detail.toggle_claude_picker(window, cx);
                            }))
                    })
                    .child(if picker_open {
                        "Close sessions"
                    } else {
                        "Send to Claude…"
                    }),
            )
    }

    /// Notes grouped by file inside `C2 Soft` `panel` cards with compact 1-line
    /// rows (`L49` monospace badge + truncated preview + hover delete `×`).
    fn render_grouped_note_cards(
        &self,
        notes: &[&ReviewNote],
        empty_title: &'static str,
        empty_hint: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if notes.is_empty() {
            return render_empty_notes_card(empty_title, empty_hint);
        }

        // Group notes by file path preserving insertion order.
        let mut groups: Vec<(&str, Vec<&ReviewNote>)> = Vec::new();
        for note in notes {
            if let Some((_, list)) = groups.iter_mut().find(|(path, _)| *path == note.path) {
                list.push(note);
            } else {
                groups.push((note.path.as_str(), vec![note]));
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(
                groups
                    .into_iter()
                    .enumerate()
                    .map(|(group_index, (path, group_notes))| {
                        self.render_note_file_card(group_index, path, &group_notes, cx)
                    }),
            )
            .into_any_element()
    }

    /// One file's grouped `C2 Soft` card of notes.
    fn render_note_file_card(
        &self,
        group_index: usize,
        path: &str,
        group_notes: &[&ReviewNote],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let group_count = group_notes.len();
        let file_index = self
            .loaded_files()
            .iter()
            .position(|loaded| loaded.filename() == path);
        let card_head = div()
            .id(("note-card-head", group_index))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(9.))
            .py(px(5.))
            .bg(theme::card_header_bg())
            .border_b_1()
            .border_color(theme::card_header_border())
            .when_some(file_index, |head, file| {
                head.cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        detail.show_file_in_diff(file, cx);
                    }))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .child(FilePathLabel::new(("note-path", group_index), path.to_owned())),
            )
            .when(group_count > 1, |head| {
                head.child(
                    div()
                        .relative()
                        .top(px(0.5))
                        .flex_none()
                        .text_size(px(10.5))
                        .line_height(px(14.))
                        .text_color(theme::muted())
                        .child(NumberFlow::label(group_count.to_string())),
                )
            });

        let mut card_body = div().flex().flex_col();
        for (note_idx, note) in group_notes.iter().enumerate() {
            card_body = card_body
                .when(note_idx > 0, |body| {
                    body.child(div().w_full().h(px(1.)).bg(theme::card_divider()))
                })
                .child(self.render_compact_note_row(note, cx));
        }

        div()
            .rounded(px(8.))
            .bg(theme::panel())
            .border_1()
            .border_color(theme::border())
            .overflow_hidden()
            .child(card_head)
            .child(card_body)
    }

    /// One compact 1-line note row inside a file card.
    fn render_compact_note_row(
        &self,
        note: &ReviewNote,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = note.id;
        let outdated =
            !note.matches_revision(self.shown_head_sha(), self.shown_base_sha.as_deref());
        let line_tag = compact_line_tag(&note.anchor, outdated);
        let body = note.body.clone();
        let preview = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = SharedString::from(format!("{id:?}"));

        div()
            .id(element_id("note-row", &key))
            .group("note-row")
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(9.))
            .py(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(theme::hover()))
            .tooltip(TextTooltip::builder(body.clone()))
            .on_click(cx.listener(move |detail, _, _, cx| detail.reveal_note(id, cx)))
            .child(
                div()
                    .flex_none()
                    .px(px(5.))
                    .py(px(1.))
                    .rounded(px(4.))
                    .bg(theme::background())
                    .border_1()
                    .border_color(if outdated {
                        theme::removed()
                    } else {
                        theme::border()
                    })
                    .font_family(theme::MONO_FONT)
                    .text_size(px(10.5))
                    .line_height(px(14.))
                    .text_color(if outdated {
                        theme::removed()
                    } else {
                        theme::muted()
                    })
                    .child(NumberFlow::label(line_tag)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(theme::text())
                    .truncate()
                    .child(preview),
            )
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
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(body.clone()));
                        }),
                    ),
                )
            })
            .child(
                div()
                    .id(element_id("note-delete", &key))
                    .flex_none()
                    .size(px(18.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .line_height(px(14.))
                    .text_color(theme::subtle())
                    .opacity(0.65)
                    .group_hover("note-row", |style| style.opacity(1.))
                    .hover(|style| {
                        style
                            .bg(theme::danger_hover_bg())
                            .text_color(theme::danger())
                    })
                    .tooltip(TextTooltip::builder("Delete note"))
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        cx.stop_propagation();
                        detail.delete_note(id, cx);
                    }))
                    .child("×"),
            )
    }
}

/// Quiet inline notice shown in place of verdict buttons on the viewer's own PR.
fn render_own_pr_hint() -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(7.))
        .px(px(8.))
        .py(px(5.))
        .rounded(px(6.))
        .bg(theme::panel())
        .border_1()
        .border_color(theme::border())
        .text_size(px(11.5))
        .line_height(px(16.))
        .text_color(theme::muted())
        .child(
            div()
                .flex_none()
                .mt(px(5.))
                .size(px(6.))
                .rounded_full()
                .bg(theme::subtle()),
        )
        .child("Your own PR — reviews post as comments only")
        .into_any_element()
}

/// Empty state card when no draft comments or local notes exist yet.
fn render_empty_notes_card(title: &'static str, hint: &'static str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(10.))
        .py(px(12.))
        .rounded(px(8.))
        .bg(theme::panel())
        .border_1()
        .border_color(theme::border())
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::muted())
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme::subtle())
                .child(hint),
        )
        .into_any_element()
}

/// Compact monospace line badge (`L49`, `L10–14`, `L49 old`, `Outdated · L49`).
fn compact_line_tag(anchor: &NoteAnchor, outdated: bool) -> String {
    let base = match anchor {
        NoteAnchor::Line {
            side,
            line,
            start_line,
        } => {
            let side = match side {
                LineSide::New => "",
                LineSide::Old => " old",
            };
            match start_line {
                Some(start) if *start != *line => format!("L{start}–{line}{side}"),
                Some(_) | None => format!("L{line}{side}"),
            }
        }
        NoteAnchor::Reply { .. } => "Reply".to_owned(),
    };
    if outdated {
        format!("Outdated · {base}")
    } else {
        base
    }
}

fn render_notice_banner(text: &'static str) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(9.))
        .py(px(7.))
        .rounded(px(6.))
        .bg(theme::panel())
        .border_1()
        .border_color(theme::border())
        .text_size(px(11.5))
        .text_color(theme::muted())
        .child(text)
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
    None,
    Submitting,
    CommentPosting,
    CheckingFailure,
}

impl SubmitWait {
    fn of(is_submitting: bool, is_posting_single: bool, is_checking_failure: bool) -> Self {
        match (is_submitting, is_posting_single, is_checking_failure) {
            (true, _, _) => Self::Submitting,
            (false, true, _) => Self::CommentPosting,
            (false, false, true) => Self::CheckingFailure,
            (false, false, false) => Self::None,
        }
    }

    fn label_for(self, event: ReviewEvent, count: usize) -> String {
        match self {
            Self::Submitting => return "Submitting…".to_owned(),
            Self::CommentPosting => return "Waiting for a comment to post…".to_owned(),
            Self::CheckingFailure => return "Checking what GitHub received…".to_owned(),
            Self::None => {}
        }
        let suffix = match count {
            0 => String::new(),
            1 => " (1 comment)".to_owned(),
            _ => format!(" ({count} comments)"),
        };
        match event {
            ReviewEvent::Approve => format!("Approve{suffix}"),
            ReviewEvent::RequestChanges => format!("Request changes{suffix}"),
            ReviewEvent::Comment => {
                if count == 0 {
                    "Submit comment".to_owned()
                } else {
                    format!("Post review{suffix}")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_label_says_what_or_why_not() {
        let label = |submitting, posting, checking, event, count| {
            SubmitWait::of(submitting, posting, checking).label_for(event, count)
        };
        assert_eq!(
            label(false, false, false, ReviewEvent::Comment, 0),
            "Submit comment"
        );
        assert_eq!(
            label(false, false, false, ReviewEvent::Comment, 1),
            "Post review (1 comment)"
        );
        assert_eq!(
            label(false, false, false, ReviewEvent::Comment, 3),
            "Post review (3 comments)"
        );
        assert_eq!(
            label(false, false, false, ReviewEvent::Approve, 1),
            "Approve (1 comment)"
        );
        assert_eq!(
            label(false, false, false, ReviewEvent::RequestChanges, 0),
            "Request changes"
        );
        assert_eq!(
            label(false, true, true, ReviewEvent::Comment, 3),
            "Waiting for a comment to post…"
        );
        assert_eq!(
            label(true, true, true, ReviewEvent::Comment, 3),
            "Submitting…"
        );
        assert_eq!(
            label(false, false, true, ReviewEvent::Comment, 3),
            "Checking what GitHub received…"
        );
    }
}
