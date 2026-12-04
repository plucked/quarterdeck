use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};
use qd_github::PullRequest;

use super::ReviewQueue;
use super::pin_button::{PinMark, render_pin_button};
use super::sidebar_rendering::{card_row_frame, render_meta};
use crate::theme;

/// The state dot before a placeholder's name.
const PLACEHOLDER_DOT_SIZE: f32 = 7.;
/// A placeholder's note while the next refresh reads it.
const PLACEHOLDER_UNREAD: &str = "Read again at the next refresh";
/// A placeholder's note once GitHub answered 404 or 410 for it.
const PLACEHOLDER_NOT_FOUND: &str = "Not found on GitHub";

impl ReviewQueue {
    /// A pin whose pull request is not known yet (its cached row went with
    /// Clear cache): `owner/name#number` and that the next refresh reads
    /// it, or, once GitHub answered 404 or 410 for it (`is_not_found`),
    /// that it was not found; with its pin button; not selectable.
    pub(super) fn render_pin_placeholder_row(
        pull_request: &PullRequest,
        is_not_found: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let number = pull_request.number;
        card_row_frame(("pin-placeholder", pull_request.id), false)
            .debug_selector(move || format!("queue-pin-placeholder-{number}"))
            .cursor_default()
            .px(px(10.))
            .py(px(7.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .size(px(PLACEHOLDER_DOT_SIZE))
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(theme::border_strong()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::muted())
                            .truncate()
                            .child(format!(
                                "{}#{}",
                                pull_request.repo.full_name(),
                                pull_request.number
                            )),
                    )
                    .child(render_pin_button(pull_request.id, PinMark::Pinned, cx)),
            )
            .child(
                div()
                    .pl(px(13.))
                    .debug_selector(move || {
                        format!(
                            "queue-pin-note-{number} {}",
                            placeholder_note(is_not_found)
                        )
                    })
                    .child(render_meta(placeholder_note(is_not_found))),
            )
            .into_any_element()
    }

    /// The Pinned tab's note while nothing is pinned: how to pin.
    pub(super) fn render_pinned_hint() -> AnyElement {
        div()
            .debug_selector(|| "queue-pinned-hint".into())
            .px(px(10.))
            .py(px(10.))
            .text_xs()
            .text_color(theme::subtle())
            .child("Nothing pinned yet. Hover a pull request and click its pin, or select it and press P.")
            .into_any_element()
    }
}

/// What a placeholder's second line says: when it is read, or that GitHub
/// did not find it.
fn placeholder_note(is_not_found: bool) -> &'static str {
    if is_not_found {
        PLACEHOLDER_NOT_FOUND
    } else {
        PLACEHOLDER_UNREAD
    }
}
