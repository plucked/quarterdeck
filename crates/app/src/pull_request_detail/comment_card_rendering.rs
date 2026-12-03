use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use qd_cache::{NoteAnchor, NoteDestination, NoteId, ReviewNote};
use qd_github::{ReviewThread, ThreadComment};

use super::card_place::CardPlace;
use super::comment_card::CommentCard;
use super::comment_editor::{CommentEditor, EditorTarget};
use super::comment_now::CommentNow;
use super::github_placement::GitHubPlacement;
use super::lines_label::lines_label;
use super::post_report::PostReport;
use super::pull_request_detail::PullRequestDetail;
use super::review_comments::note_key;
use super::single_comment_kind::SingleCommentKind;
use super::thread_label::ThreadLabel;
use super::thread_link::thread_link;
use super::thread_resolution::ThreadResolution;
use crate::avatar_images::Avatar;
use crate::controls::{
    Button, IconButton, IconButtonTone, NumberFlow, Pill, PillStyle, TextTooltip,
};
use crate::diff_view::{FileTextLoad, frame_file_row};
use crate::display_text::short_date;
use crate::markdown_view::MarkdownView;
use crate::text_area::MarkdownEditor;
use crate::theme;

/// A comment author's avatar in the comment's header line.
const COMMENT_AVATAR_SIZE: f32 = 18.;
/// The copy-link button's icon, and its tooltip until clicked.
const LINK_ICON: &str = "icons/format-link.svg";
const COPY_LINK_TOOLTIP: &str = "Copy link to this conversation";
/// The copy-link button's icon for a moment after a click.
const COPIED_ICON: &str = "icons/check.svg";
/// The mark on a GitHub comment that goes, or went, to GitHub on its file.
const FILE_COMMENT_MARK: &str = "File comment";
/// What a GitHub comment on the whole file read back is, when it links lines.
const LINKED_FILE_COMMENT_TOOLTIP: &str = "Posted on GitHub as a comment on the file, with a link to these lines: GitHub's API takes line comments only on changed lines and their context.";
/// What a GitHub comment on the whole file read back is, without a link.
const FILE_COMMENT_TOOLTIP: &str = "A comment on the whole file.";
/// Why a GitHub draft beyond the patch carries the mark.
pub(super) const FILE_COMMENT_DRAFT_TOOLTIP: &str = "GitHub's API takes line comments only on changed lines and their context, so this goes to GitHub as a comment on the file, led by a link to its lines.";
/// The narrowest an editor's hint gets beside its buttons (narrower, the
/// buttons go below it); alone on its line it takes the line, however narrow.
const EDITOR_HINT_WIDTH: f32 = 200.;

/// What the first comment's header shows for its whole conversation: the
/// conversation's badges, beside the comment's, and its buttons, around the
/// comment's Edit and Delete.
#[derive(Default)]
struct ThreadHeaderParts {
    /// Resolved, Outdated, then the lines it is on when the card does not
    /// sit under them (`ThreadLabel`).
    badges: Vec<AnyElement>,
    /// Copy link, first among the actions.
    link: Option<IconButton>,
    /// Show in file, after the link, on a card under the file header whose
    /// lines the diff hides.
    show_in_file: Option<Button>,
    /// Resolve or Reopen, last among the actions.
    resolution: Option<Button>,
}

/// The line before an editor's buttons, in its color.
struct EditorHint {
    text: SharedString,
    color: gpui::Rgba,
}

impl PullRequestDetail {
    /// Card `card` of the diff, inside its file's frame: a GitHub
    /// conversation with its draft replies, or one of the user's notes.
    pub(super) fn render_comment_card_row(
        &self,
        card: usize,
        place: CardPlace,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(placed) = self.review().cards.get(card) else {
            return div().into_any_element();
        };
        let show_in_file = self.render_show_in_file_button(card, place, cx);
        let content = match &placed.card {
            CommentCard::Thread { thread, replies } => self
                .review()
                .comments
                .github
                .as_ref()
                .and_then(|state| state.threads.get(*thread))
                .map(|thread| {
                    self.render_thread_card(thread, replies, place, show_in_file, cx)
                        .into_any_element()
                }),
            CommentCard::Note(id) => self.review().comments.note(*id).map(|note| {
                self.render_note_card(note, show_in_file, cx)
                    .into_any_element()
            }),
        };
        frame_file_row(div().px_4().py_1p5().children(content)).into_any_element()
    }

    /// Show in file on card `card` at `place`: offered under the file header
    /// when the card has lines at the shown revision the diff hides; it
    /// reveals them (`show_card_in_file`) so the card sits under its line.
    /// While the file's text loads it waits, saying so.
    fn render_show_in_file_button(
        &self,
        card: usize,
        place: CardPlace,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if place != CardPlace::UnderHeader {
            return None;
        }
        let file = self.card_lines_to_reveal(card)?.line.file;
        let is_loading = self.context_loads().load_of(file) == Some(&FileTextLoad::Loading);
        let label = if is_loading {
            "Loading the file…"
        } else {
            "Show in file"
        };
        Some(
            Button::new(element_id("show-in-file", &card.to_string()), label)
                .ghost()
                .disabled(is_loading)
                .on_click(cx.listener(move |detail, _, _, cx| {
                    detail.show_card_in_file(card, cx);
                })),
        )
    }

    /// The editor of a new comment under its line, inside its file's frame.
    pub(super) fn render_composer_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = &self.review().editor else {
            return div().into_any_element();
        };
        let EditorTarget::NewComment {
            side,
            line,
            start_line,
            ..
        } = &editor.target
        else {
            return div().into_any_element();
        };
        let lines = lines_label(*side, *line, *start_line);
        let range_hint = if editor.text.read(cx).suggestion_anchors_range() {
            "This suggestion is anchored here. Start a new comment to suggest a different range."
        } else {
            "Drag across code lines or Shift-click another line’s + to select a range."
        };
        let save_label = match self.active_destination() {
            NoteDestination::GitHub => "Add to review",
            NoteDestination::Local => "Save note",
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("composer-line")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Comment on {}", lines.to_lowercase()))
                            .tooltip(TextTooltip::builder(range_hint)),
                    )
                    .children(self.render_suggestion_button(editor)),
            )
            .child(self.render_composer_destination(cx));
        // How a GitHub comment on lines beyond the patch goes, said before anything is typed.
        let notice = editor
            .github_placement
            .as_ref()
            .filter(|_| self.active_destination() == NoteDestination::GitHub)
            .and_then(GitHubPlacement::notice)
            .map(|notice| {
                div()
                    .debug_selector(|| "composer-file-comment-notice".into())
                    .text_xs()
                    .text_color(theme::muted())
                    .child(notice)
            });
        let composer = div()
            .debug_selector(|| "comment-composer".into())
            .flex()
            .flex_col()
            .min_w_0()
            .gap_2()
            .bg(theme::panel())
            .px_4()
            .py_3()
            .child(header)
            .child(self.render_editor_text(editor))
            .children(notice)
            .child(self.render_editor_buttons("composer", save_label, cx));
        frame_file_row(composer).into_any_element()
    }

    /// Offers the anchored head-side code as an editable replacement in a GitHub draft.
    fn render_suggestion_button(&self, editor: &CommentEditor) -> Option<Button> {
        if self.active_destination() != NoteDestination::GitHub {
            return None;
        }
        let source = editor.suggestion_source.clone()?;
        let area = editor.text.clone();
        Some(
            Button::new("composer-suggest-change", "Suggest change")
                .ghost()
                .on_click(move |_, window, cx| {
                    area.update(cx, |area, cx| {
                        area.insert_suggestion(&source, cx);
                        area.focus(window);
                    });
                }),
        )
    }

    /// Where the new comment goes: a GitHub / Local switch on a single pull
    /// request (kept for the next comments), else a local note.
    fn render_composer_destination(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.can_review_on_github() {
            return div()
                .text_color(theme::renamed())
                .child("Local note")
                .into_any_element();
        }
        self.render_destination_control("composer-destination", "GitHub draft", "Local note", cx)
            .quiet()
            .into_any_element()
    }

    /// A GitHub conversation: every comment (the first one's header also
    /// carrying the conversation's state and actions), the viewer's draft
    /// replies, and a reply editor or button.
    fn render_thread_card(
        &self,
        thread: &ReviewThread,
        replies: &[NoteId],
        place: CardPlace,
        show_in_file: Option<Button>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let thread_id = thread.id.clone();

        // Every comment, the first with the conversation's state and actions.
        let mut parts = self.thread_header_parts(thread, place, cx);
        parts.show_in_file = show_in_file;
        let mut thread_parts = Some(parts);
        let mut card = card_frame().debug_selector(|| format!("thread-card-{thread_id}"));
        for comment in &thread.comments {
            card = card.child(self.render_thread_comment(comment, thread_parts.take(), cx));
        }
        // GitHub sends no conversation without comments; should one come, its
        // state and actions still show on a line of their own.
        if let Some(parts) = thread_parts {
            let ThreadHeaderParts {
                badges,
                link,
                show_in_file,
                resolution,
            } = parts;
            let actions = link
                .map(IntoElement::into_any_element)
                .into_iter()
                .chain(show_in_file.map(IntoElement::into_any_element))
                .chain(resolution.map(IntoElement::into_any_element))
                .collect();
            card = card.child(render_header_row(div().children(badges), actions));
        }

        // Then the viewer's draft replies.
        for reply in replies {
            if let Some(note) = self.review().comments.note(*reply) {
                card = card.child(self.render_note_body(note, "Draft reply", None, cx));
            }
        }

        // A reply: the editor while writing one, else the button.
        let is_replying = matches!(
            self.review().editor.as_ref().map(|editor| &editor.target),
            Some(EditorTarget::Reply { thread_id: replying, .. }) if *replying == thread.id
        );
        if is_replying && let Some(editor) = &self.review().editor {
            card = card
                .child(self.render_editor_text(editor))
                .child(self.render_editor_buttons(
                    element_id("reply", &thread_id),
                    "Add reply",
                    cx,
                ));
        } else if thread.permissions.can_reply {
            let path = thread.path.clone();
            card = card.child(
                div().child(
                    Button::new(element_id("reply-open", &thread_id), "Reply")
                        .ghost()
                        .on_click(cx.listener(move |detail, _, window, cx| {
                            detail.open_editor(
                                EditorTarget::Reply {
                                    thread_id: thread_id.clone(),
                                    path: path.clone(),
                                },
                                "",
                                window,
                                cx,
                            );
                        })),
                ),
            );
        }
        card
    }

    /// What the first comment's header shows for the whole conversation:
    /// its Resolved and Outdated badges, the lines it is on when its card at
    /// `place` does not sit under them (a file comment's linked lines with
    /// its mark), the copy-link button (an `https` link only) and Resolve /
    /// Reopen when GitHub permits it.
    fn thread_header_parts(
        &self,
        thread: &ReviewThread,
        place: CardPlace,
        cx: &mut Context<Self>,
    ) -> ThreadHeaderParts {
        // The conversation's state.
        let mut badges = Vec::new();
        if thread.is_resolved {
            badges.push(render_badge("Resolved", theme::success()).into_any_element());
        }
        if thread.is_outdated {
            let original = thread
                .original_line
                .map_or_else(String::new, |line| format!(" (was line {line})"));
            badges.push(
                render_badge(format!("Outdated{original}"), theme::muted()).into_any_element(),
            );
        }

        // The lines it is on, when the card does not sit under them.
        let lines = self.review().comments.file_comment_lines(&thread.id);
        match ThreadLabel::decide(thread, lines, place) {
            ThreadLabel::None => {}
            ThreadLabel::Lines(label) => badges.push(render_lines_label(label)),
            ThreadLabel::FileComment(label) => {
                let tooltip = match label {
                    Some(_) => LINKED_FILE_COMMENT_TOOLTIP,
                    None => FILE_COMMENT_TOOLTIP,
                };
                badges.extend(label.map(render_lines_label));
                badges.push(render_file_comment_mark(
                    element_id("thread-file-comment", &thread.id),
                    tooltip,
                ));
            }
        }

        // Its link, then resolving or reopening it.
        let link = thread_link(thread).map(|link| self.render_copy_link_button(thread, link, cx));
        let resolution = ThreadResolution::offered_for(thread).map(|resolution| {
            let resolving_id = thread.id.clone();
            Button::new(element_id("resolve", &thread.id), resolution.label())
                .ghost()
                .on_click(cx.listener(move |detail, _, _, cx| {
                    detail.set_thread_resolution(resolving_id.clone(), resolution, cx);
                }))
        });
        ThreadHeaderParts {
            badges,
            link,
            show_in_file: None,
            resolution,
        }
    }

    /// The button copying `link`, the conversation's page on GitHub, to the
    /// clipboard; for a moment after a click it shows a check in the accent
    /// color and says the link was copied.
    fn render_copy_link_button(
        &self,
        thread: &ReviewThread,
        link: &str,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let (icon, tooltip, tone) = if self.is_thread_link_copied(&thread.id) {
            (COPIED_ICON, "Copied", IconButtonTone::Accent)
        } else {
            (LINK_ICON, COPY_LINK_TOOLTIP, IconButtonTone::Quiet)
        };
        let (thread_id, link) = (thread.id.clone(), link.to_owned());
        IconButton::new(element_id("copy-thread-link", &thread.id), icon, tooltip)
            .tone(tone)
            .on_click(cx.listener(move |detail, _, _, cx| {
                detail.copy_thread_link(thread_id.clone(), link.clone(), cx);
            }))
    }

    /// One GitHub comment: author, date, pending mark, body, and edit and
    /// delete when the viewer may; the editor while it is being edited. The
    /// first comment of a conversation gets `thread_parts` (its state and
    /// actions) in its header; the ones after it get a divider above.
    fn render_thread_comment(
        &self,
        comment: &ThreadComment,
        thread_parts: Option<ThreadHeaderParts>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let editing = self.review().editor.as_ref().filter(|editor| {
            matches!(
                &editor.target,
                EditorTarget::EditGitHubComment { comment_id } if *comment_id == comment.id
            )
        });
        let is_editing = editing.is_some();
        let has_divider = thread_parts.is_none();
        let ThreadHeaderParts {
            mut badges,
            link,
            show_in_file,
            resolution,
        } = thread_parts.unwrap_or_default();

        // Who wrote it and when, then the badges: the conversation's, then its own.
        if comment.is_pending {
            badges.push(render_badge("Pending on GitHub", theme::accent()).into_any_element());
        }
        let selector = |name: &'static str| move || format!("{name}-{}", comment.id);
        let leading = div()
            .debug_selector(selector("thread-comment-leading"))
            .when(!comment.author_avatar_url.is_empty(), |leading| {
                leading.child(Avatar::new(
                    comment.author_avatar_url.clone(),
                    px(COMMENT_AVATAR_SIZE),
                ))
            })
            .child(
                div()
                    .debug_selector(selector("thread-comment-login"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(comment.author_login.clone()),
            )
            .child(
                div()
                    .debug_selector(selector("thread-comment-date"))
                    .text_color(theme::subtle())
                    .child(NumberFlow::label(short_date(&comment.created_at))),
            )
            .when(!badges.is_empty(), |leading| {
                leading.child(
                    div()
                        .debug_selector(selector("thread-comment-badges"))
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(badges),
                )
            });

        // The link, Show in file, this comment's Edit and Delete, then resolving the conversation.
        let mut actions: Vec<AnyElement> = link
            .map(IntoElement::into_any_element)
            .into_iter()
            .chain(show_in_file.map(IntoElement::into_any_element))
            .collect();
        actions.extend(Self::render_comment_actions(comment, is_editing, cx));
        actions.extend(resolution.map(IntoElement::into_any_element));

        // The header, then the body or its editor.
        let header =
            render_header_row(leading, actions).debug_selector(selector("thread-comment-header"));
        let body = self.render_comment_body(
            editing,
            element_id("edit", &comment.id),
            "Save on GitHub",
            &comment.id,
            cx,
        );
        div()
            .id(element_id("thread-comment", &comment.id))
            .flex()
            .flex_col()
            .gap_1()
            .when(has_divider, |comment| {
                comment.pt_2().border_t_1().border_color(theme::border())
            })
            .child(header)
            .child(body)
    }

    /// A GitHub comment's Edit (unless it is being edited) and Delete, as
    /// far as the viewer may.
    fn render_comment_actions(
        comment: &ThreadComment,
        is_editing: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut actions = Vec::new();
        if comment.can_update && !is_editing {
            let (id, body) = (comment.id.clone(), comment.body.clone());
            actions.push(
                Button::new(element_id("edit-comment", &comment.id), "Edit")
                    .ghost()
                    .on_click(cx.listener(move |detail, _, window, cx| {
                        detail.open_editor(
                            EditorTarget::EditGitHubComment {
                                comment_id: id.clone(),
                            },
                            &body,
                            window,
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        if comment.can_delete {
            let id = comment.id.clone();
            actions.push(
                Button::new(element_id("delete-comment", &comment.id), "Delete")
                    .ghost()
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        detail.delete_github_comment(id.clone(), cx);
                    }))
                    .into_any_element(),
            );
        }
        actions
    }

    /// One of the user's notes as a card of its own.
    fn render_note_card(
        &self,
        note: &ReviewNote,
        show_in_file: Option<Button>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = if note.matches_revision(self.shown_head_sha(), self.shown_base_sha.as_deref())
        {
            match note.destination {
                NoteDestination::GitHub => "Draft · posted with your review",
                NoteDestination::Local => "Local note",
            }
        } else {
            "Outdated note"
        };
        card_frame().child(self.render_note_body(note, label, show_in_file, cx))
    }

    /// A note's label, lines, body and Show in file (when given), edit and
    /// delete buttons; the editor while it is being edited.
    fn render_note_body(
        &self,
        note: &ReviewNote,
        label: &'static str,
        show_in_file: Option<Button>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let id = note.id;
        let editing = self.review().editor.as_ref().filter(
            |editor| matches!(&editor.target, EditorTarget::EditNote(edited) if *edited == id),
        );
        let is_editing = editing.is_some();
        let lines = match &note.anchor {
            NoteAnchor::Line {
                side,
                line,
                start_line,
            } => lines_label(*side, *line, *start_line),
            NoteAnchor::Reply { .. } => String::new(),
        };
        let color = match note.destination {
            NoteDestination::GitHub => theme::accent(),
            NoteDestination::Local => theme::renamed(),
        };
        let key = SharedString::from(note_key(id));
        let is_file_comment = self.review().file_comment_drafts.contains(&id);
        let leading = div()
            .child(render_badge(label, color))
            .child(
                div()
                    .text_color(theme::subtle())
                    .child(NumberFlow::label(lines)),
            )
            .when(is_file_comment, |leading| {
                leading.child(render_file_comment_mark(
                    element_id("file-comment-mark", &key),
                    FILE_COMMENT_DRAFT_TOOLTIP,
                ))
            });
        let mut actions: Vec<AnyElement> = show_in_file
            .map(IntoElement::into_any_element)
            .into_iter()
            .collect();
        if !is_editing {
            let body = note.body.clone();
            actions.push(
                Button::new(element_id("edit-note", &key), "Edit")
                    .ghost()
                    .on_click(cx.listener(move |detail, _, window, cx| {
                        detail.open_editor(EditorTarget::EditNote(id), &body, window, cx);
                    }))
                    .into_any_element(),
            );
        }
        actions.push(
            Button::new(element_id("delete-note", &key), "Delete")
                .ghost()
                .on_click(cx.listener(move |detail, _, _, cx| detail.delete_note(id, cx)))
                .into_any_element(),
        );
        let header = render_header_row(leading, actions);
        let body = self.render_comment_body(
            editing,
            element_id("edit-note-save", &key),
            "Save",
            &key,
            cx,
        );
        div()
            .id(element_id("note-body", &key))
            .flex()
            .flex_col()
            .gap_1()
            .child(header)
            .child(body)
    }

    /// A comment's body: while `editing`, its editor with cancel and
    /// `save_label` (buttons under `editor_id`); else the body with `key`
    /// as Markdown.
    fn render_comment_body(
        &self,
        editing: Option<&CommentEditor>,
        editor_id: gpui::ElementId,
        save_label: &'static str,
        key: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match editing {
            Some(editor) => div()
                .flex()
                .flex_col()
                .gap_1()
                .child(self.render_editor_text(editor))
                .child(self.render_editor_buttons(editor_id, save_label, cx))
                .into_any_element(),
            None => self.render_markdown(key),
        }
    }

    /// Shows formatting for the destination of this editor, including GitHub
    /// replies and edits opened while Local is selected in the review panel.
    fn render_editor_text(&self, editor: &CommentEditor) -> AnyElement {
        match self.editor_destination(&editor.target) {
            NoteDestination::GitHub => MarkdownEditor::new(editor.text.clone()).into_any_element(),
            NoteDestination::Local => div()
                .min_w_0()
                .rounded_md()
                .border_1()
                .border_color(theme::border_strong())
                .bg(theme::background())
                .child(editor.text.clone())
                .into_any_element(),
        }
    }

    /// A comment body as Markdown (selectable, links open).
    fn render_markdown(&self, key: &str) -> AnyElement {
        match self.review().comments.document(key) {
            Some(document) => div()
                .text_sm()
                .child(MarkdownView::new(
                    SharedString::from(format!("comment-{key}")),
                    document,
                ))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// The buttons under an open editor: Cancel, Comment now / Reply now
    /// when the editor offers it, and save; before them a line saying what
    /// the GitHub actions do, why posting right away waits, or why it failed
    /// (in the danger color). The buttons are one item of the row, so they
    /// move below the hint together instead of leaving it squeezed beside
    /// some of them, and wrap among themselves only when a line cannot hold
    /// them; both rows space their items with gaps and no auto margin, so
    /// the gaps hold on every line.
    fn render_editor_buttons(
        &self,
        id: impl Into<gpui::ElementId>,
        save_label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id: gpui::ElementId = id.into();
        let editor = self.review().editor.as_ref();
        let is_empty = editor.is_none_or(|editor| editor.text.read(cx).text().trim().is_empty());
        let now = self.comment_now(cx);
        let kind = editor.and_then(|editor| SingleCommentKind::of(&editor.target));
        let hint = editor.and_then(|editor| self.editor_hint(editor, now, kind));

        // Posting right away, between Cancel and save, while offered.
        let now_button = kind.filter(|_| now.is_offered()).map(|kind| {
            Button::new(
                gpui::ElementId::NamedChild(Box::new(id.clone()), "now".into()),
                now_button_label(now, kind),
            )
            .disabled(now != CommentNow::Ready)
            .on_click(cx.listener(|detail, _, window, cx| detail.post_comment_now(window, cx)))
        });
        let hint_selector = id.clone();
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                Button::new(
                    gpui::ElementId::NamedChild(Box::new(id.clone()), "cancel".into()),
                    "Cancel",
                )
                .ghost()
                .on_click(cx.listener(|detail, _, window, cx| detail.close_editor(window, cx))),
            )
            .children(now_button)
            .child(
                Button::new(
                    gpui::ElementId::NamedChild(Box::new(id), "save".into()),
                    format!("{save_label}  ⌘↩"),
                )
                .primary()
                .disabled(is_empty || now == CommentNow::Posting)
                .on_click(cx.listener(|detail, _, window, cx| detail.save_editor(window, cx))),
            );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            .children(hint.map(|hint| {
                div()
                    .debug_selector(move || format!("{hint_selector}-hint"))
                    .flex_grow()
                    .flex_shrink()
                    .flex_basis(gpui::px(EDITOR_HINT_WIDTH))
                    .min_w_0()
                    .text_xs()
                    .text_color(hint.color)
                    .child(hint.text)
            }))
            .child(buttons)
    }

    /// The line before `editor`'s buttons: what became of Comment now
    /// (`PostReport`: why it failed and that it may have been posted, in the
    /// danger color, or that it was posted); else,
    /// while it is offered (`now`, for `kind`), what the two actions do or
    /// why posting right away waits; else, for a GitHub draft, when it posts.
    fn editor_hint(
        &self,
        editor: &CommentEditor,
        now: CommentNow,
        kind: Option<SingleCommentKind>,
    ) -> Option<EditorHint> {
        if let Some(kind) = kind
            && let Some(report) = PostReport::of(
                editor.post_outcome.as_ref(),
                editor.may_have_been_posted,
                now,
                kind,
            )
        {
            let color = if report.is_alarming {
                theme::danger()
            } else {
                theme::muted()
            };
            return Some(EditorHint {
                text: report.text.into(),
                color,
            });
        }
        let is_review_draft = match editor.target {
            EditorTarget::NewComment { .. } => self.active_destination() == NoteDestination::GitHub,
            EditorTarget::Reply { .. } => true,
            EditorTarget::EditNote(_) | EditorTarget::EditGitHubComment { .. } => false,
        };
        let text = kind
            .and_then(|kind| now.hint(kind))
            .or_else(|| is_review_draft.then_some("Posts when you submit your review."))?;
        Some(EditorHint {
            text: text.into(),
            color: theme::muted(),
        })
    }
}

/// The Comment now / Reply now button's label: what it does and its keys,
/// or that it is posting.
fn now_button_label(now: CommentNow, kind: SingleCommentKind) -> SharedString {
    match now {
        CommentNow::Posting => "Posting…".into(),
        CommentNow::Absent | CommentNow::Ready | CommentNow::Blocked(_) => {
            format!("{}  ⇧⌘↩", kind.now_label()).into()
        }
    }
}

/// A card's quiet label of the lines it is about (`Lines 100–110`).
fn render_lines_label(label: String) -> AnyElement {
    div()
        .text_color(theme::subtle())
        .child(NumberFlow::label(label))
        .into_any_element()
}

/// The quiet "File comment" mark with `tooltip` saying why, under `id`
/// (its debug selector too): on a GitHub draft beyond the patch, in its
/// card and in the Review tab's list, and on a file comment read back.
pub(super) fn render_file_comment_mark(id: gpui::ElementId, tooltip: &'static str) -> AnyElement {
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector.clone())
        .flex_none()
        .child(render_badge(FILE_COMMENT_MARK, theme::muted()))
        .tooltip(TextTooltip::builder(tooltip))
        .into_any_element()
}

/// An element id made of a name and a key (a comment or note id).
pub(super) fn element_id(name: &str, key: &str) -> gpui::ElementId {
    gpui::ElementId::Name(format!("{name}-{key}").into())
}

/// A comment card's header line: `leading` (who wrote it and when, badges)
/// at the left, `actions` at the right (left out when there are none, so
/// it takes no room), all in `text_xs`. Lines break at the parts' full
/// widths, so neither part is squeezed beside the other: in a narrow pane
/// the actions move onto a line of their own, still at the right, and a
/// part wider than its own line wraps within it.
///
/// The row itself has no column gap. Taffy (gpui's layout) gives a flex
/// line's spare room to the auto margins on it and then skips the step that
/// adds the gaps, so every gap on the line is 0 and the auto-margined item
/// also ends the sum of the gaps short of the far edge; that put an avatar,
/// a login and a date right against each other. So the leading part and the
/// actions are one item each, keeping their own gaps inside, and the actions
/// keep their distance with padding instead.
fn render_header_row(leading: Div, actions: Vec<AnyElement>) -> Div {
    let has_actions = !actions.is_empty();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_y_1()
        .text_xs()
        .child(
            leading
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x_2()
                .gap_y_1()
                .min_w_0(),
        )
        .when(has_actions, |row| {
            row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .items_center()
                    .ml_auto()
                    .pl_2()
                    .gap_1()
                    .min_w_0()
                    .children(actions),
            )
        })
}

/// The frame of a comment card.
fn card_frame() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2p5()
        .rounded_lg()
        .border_1()
        .border_color(theme::border_strong())
        .bg(theme::surface())
}

/// A small pill in `color` saying a comment's state.
#[track_caller]
fn render_badge(text: impl Into<SharedString>, color: gpui::Rgba) -> Pill {
    Pill::new(text, PillStyle::Tinted(color))
        .compact()
        .weight(FontWeight::MEDIUM)
}
