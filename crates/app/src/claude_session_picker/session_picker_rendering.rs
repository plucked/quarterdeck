use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, Render, Window, div, list,
    prelude::*, px, svg,
};

use super::claude_session_picker::ClaudeSessionPicker;
use super::session_picker_phase::SessionPickerPhase;
use super::session_picker_row::SessionPickerRow;
use crate::controls::{Button, NumberFlow, SectionLabel, TextTooltip};
use crate::scrollbar::{ScrollbarTarget, VerticalScrollbar};
use crate::text_area::{TextAreaCursorDown, TextAreaCursorUp};
use crate::theme;

const SESSION_NAME_SIZE: f32 = 12.5;
const ACTIVITY_DOT_SIZE: f32 = 5.;

impl Render for ClaudeSessionPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choosing = !matches!(
            self.phase,
            SessionPickerPhase::Sending | SessionPickerPhase::Submitted(_)
        );
        div()
            .id("claude-picker")
            .track_focus(&self.focus)
            .capture_action(cx.listener(|picker, _: &TextAreaCursorDown, _, cx| {
                picker.select_next_session(cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|picker, _: &TextAreaCursorUp, _, cx| {
                picker.select_previous_session(cx);
                cx.stop_propagation();
            }))
            .capture_key_down(cx.listener(Self::on_navigation_key))
            .on_key_down(cx.listener(Self::on_list_key))
            .w_full()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(8.))
            .border_t_1()
            .border_color(theme::border())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.render_header(cx))
                    .when(choosing, |header| {
                        header.child(self.render_search_box(window, cx))
                    }),
            )
            .when(choosing, |panel| panel.child(self.render_sessions(cx)))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(theme::border())
                    .children(self.render_feedback())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_1().min_w_0().child(self.render_destination()))
                            .child(self.render_send_actions(cx)),
                    ),
            )
    }
}

impl ClaudeSessionPicker {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = match self.phase {
            SessionPickerPhase::Sending => "Sending to Claude",
            SessionPickerPhase::Submitted(_) => "Sent to Claude",
            _ => "Send to Claude",
        };
        let shown = self.selection.visible().len();
        let total = self.sessions.len();
        let count_label = match (&self.phase, self.query.trim()) {
            (SessionPickerPhase::Loading, _) => "Finding…".to_owned(),
            (_, "") => format!(
                "{total} {}",
                if total == 1 { "session" } else { "sessions" }
            ),
            _ => format!("{shown}/{total} sessions"),
        };
        let choosing = !matches!(
            self.phase,
            SessionPickerPhase::Sending | SessionPickerPhase::Submitted(_)
        );

        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(SectionLabel::new(title).compact())
            .when(choosing, |row| {
                row.child(
                    div()
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(theme::subtle())
                        .child(NumberFlow::label(count_label)),
                )
            })
            .child(div().flex_1())
            .when(choosing, |header| {
                header.child(
                    Button::new("refresh-sessions", "Refresh")
                        .ghost()
                        .disabled(matches!(self.phase, SessionPickerPhase::Loading))
                        .on_click(cx.listener(|picker, _, _, cx| picker.refresh_sessions(cx))),
                )
            })
            .into_any_element()
    }

    /// Slim 28px search input matching the left/right panel search bars.
    fn render_search_box(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.search.read(cx).is_focused(window);
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .bg(theme::background())
            .border_1()
            .border_color(if is_focused {
                theme::accent()
            } else {
                theme::border()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|picker, _, window, cx| picker.search.read(cx).focus(window)),
            )
            .child(
                svg()
                    .path("icons/search.svg")
                    .flex_none()
                    .size(px(12.))
                    .text_color(theme::subtle()),
            )
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .when(!self.query.is_empty(), |box_el| {
                box_el.child(
                    div()
                        .id("clear-session-search")
                        .flex_none()
                        .size(px(18.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_sm()
                        .line_height(px(14.))
                        .text_color(theme::subtle())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|picker, _, window, cx| {
                            picker.clear_search(cx);
                            picker.search.read(cx).focus(window);
                        }))
                        .child("×"),
                )
            })
    }

    /// Grouped `C2 Soft` `panel` list of active Claude sessions.
    fn render_sessions(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.selection.visible().is_empty() {
            let message = match self.phase {
                SessionPickerPhase::Loading => {
                    "Looking for active Claude Code sessions on this Mac…"
                }
                SessionPickerPhase::Failed(_) => return div().into_any_element(),
                _ if !self.sessions.is_empty() => {
                    "No matching sessions. Try another name, repo or branch, or clear the search."
                }
                _ => {
                    "No active sessions with an inbox. Open Claude Code on this Mac, then refresh."
                }
            };
            return div()
                .w_full()
                .flex_1()
                .min_h_0()
                .px(px(10.))
                .py(px(12.))
                .rounded(px(8.))
                .bg(theme::panel())
                .border_1()
                .border_color(theme::border())
                .text_size(px(11.5))
                .text_color(theme::subtle())
                .child(message)
                .into_any_element();
        }
        div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .rounded(px(8.))
            .overflow_hidden()
            .border_1()
            .border_color(theme::border())
            .bg(theme::panel())
            .child(
                list(
                    self.scroll.clone(),
                    cx.processor(|picker, row: usize, _, cx| {
                        let prev_is_session = row
                            .checked_sub(1)
                            .and_then(|i| picker.rows.get(i))
                            .is_some_and(|r| matches!(r, SessionPickerRow::Session(_)));
                        match picker.rows[row] {
                            SessionPickerRow::Repository { group, count } => {
                                picker.render_repository_header(group, count)
                            }
                            SessionPickerRow::Session(index) => {
                                picker.render_session(index, prev_is_session, cx)
                            }
                        }
                    }),
                )
                .size_full(),
            )
            .child(VerticalScrollbar::new(
                "claude-sessions-scroll",
                ScrollbarTarget::EstimatedList(self.scroll.clone(), self.row_tops.clone()),
            ))
            .into_any_element()
    }

    fn render_repository_header(&self, index: usize, count: usize) -> AnyElement {
        let group = &self.groups[index];
        let details = group.repository.as_ref().map_or_else(
            || "Sessions without an available Git repository".to_owned(),
            |path| path.display().to_string(),
        );
        div()
            .id(("claude-repository", index))
            .w_full()
            .h(px(SessionPickerRow::Repository {
                group: index,
                count,
            }
            .height()))
            .pl(px(9.))
            .pr(px(14.))
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .bg(theme::card_header_bg())
            .border_b_1()
            .border_color(theme::card_header_border())
            .text_size(px(11.))
            .text_color(theme::muted())
            .tooltip(TextTooltip::builder(details))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(group.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(10.5))
                    .text_color(theme::muted())
                    .child(count.to_string()),
            )
            .into_any_element()
    }

    fn render_session(
        &self,
        index: usize,
        has_top_divider: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let session = &self.sessions[index];
        let presentation = &self.presentation[index];
        let selected = self.selection.selected() == Some(index);
        let selectable = matches!(self.phase, SessionPickerPhase::Ready);

        div()
            .id(("claude-session", index))
            .relative()
            .w_full()
            .h(px(SessionPickerRow::Session(index).height()))
            .pl(px(9.))
            .pr(px(14.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.))
            .min_w_0()
            .text_color(theme::text())
            .when(has_top_divider, |row| {
                row.border_t_1().border_color(theme::card_divider())
            })
            .when(selected, |row| {
                row.bg(theme::selected()).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(theme::accent()),
                )
            })
            .when(!selectable, |row| row.opacity(0.5))
            .when(selectable, |row| {
                row.cursor_pointer()
                    .when(!selected, |row| row.hover(|style| style.bg(theme::hover())))
                    .on_click(cx.listener(move |picker, _, window, cx| {
                        window.focus(&picker.focus);
                        picker.select_session(index, cx);
                    }))
            })
            .tooltip(TextTooltip::builder(presentation.details.clone()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(SESSION_NAME_SIZE))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .child(presentation.name.clone()),
                    )
                    .child(render_activity(&session.status)),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .truncate()
                    .font_family(theme::MONO_FONT)
                    .text_size(px(10.5))
                    .text_color(if selected {
                        theme::selected_meta()
                    } else {
                        theme::muted()
                    })
                    .child(presentation.subtitle.clone()),
            )
            .into_any_element()
    }

    fn render_destination(&self) -> AnyElement {
        let Some(index) = self.selection.selected() else {
            return div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::muted())
                        .child("Pick a session above"),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::subtle())
                        .child("↑↓ select · Enter sends"),
                )
                .into_any_element();
        };
        let presentation = &self.presentation[index];
        div()
            .id("claude-selected-destination")
            .min_w_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(1.))
            .tooltip(TextTooltip::builder(presentation.details.clone()))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text())
                    .child(format!("To {}", presentation.name)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(theme::subtle())
                    .child(self.sessions[index].working_directory.display().to_string()),
            )
            .into_any_element()
    }

    fn render_send_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        if matches!(self.phase, SessionPickerPhase::Submitted(_)) {
            return Button::new("choose-another-session", "Send to another")
                .ghost()
                .on_click(cx.listener(|picker, _, window, cx| {
                    picker.choose_another_session(window, cx);
                }))
                .into_any_element();
        }
        let label = match self.phase {
            SessionPickerPhase::Sending => "Sending…".to_owned(),
            _ => format!(
                "Send {} {}",
                self.note_count,
                if self.note_count == 1 {
                    "note"
                } else {
                    "notes"
                }
            ),
        };
        let can_send = self.can_send();
        div()
            .id("send-review-to-claude")
            .debug_selector(|| "send-review-to-claude".into())
            .flex_none()
            .h(px(30.))
            .px(px(12.))
            .rounded(px(6.))
            .bg(theme::accent())
            .text_color(theme::on_accent())
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .flex()
            .items_center()
            .justify_center()
            .when(!can_send, |btn| btn.opacity(0.42))
            .when(can_send, |btn| {
                btn.cursor_pointer()
                    .on_click(cx.listener(|picker, _, _, cx| picker.send_review(cx)))
            })
            .child(label)
            .into_any_element()
    }

    fn render_feedback(&self) -> Option<AnyElement> {
        let (message, color) = match &self.phase {
            SessionPickerPhase::Failed(error) => (error.as_str(), theme::danger()),
            SessionPickerPhase::Submitted(message) => (message.as_str(), theme::success()),
            SessionPickerPhase::Sending => ("Sending your notes…", theme::accent()),
            SessionPickerPhase::Ready | SessionPickerPhase::Loading => return None,
        };
        Some(
            div()
                .text_size(px(11.))
                .text_color(color)
                .child(message.to_owned())
                .into_any_element(),
        )
    }
}

fn render_activity(status: &str) -> AnyElement {
    let (label, color) = match status {
        "busy" => ("Working", theme::accent()),
        "waiting" => ("Needs input", theme::text()),
        "idle" => ("Idle", theme::subtle()),
        _ => ("Active", theme::muted()),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(color)
        .child(div().size(px(ACTIVITY_DOT_SIZE)).rounded_full().bg(color))
        .child(label)
        .into_any_element()
}
