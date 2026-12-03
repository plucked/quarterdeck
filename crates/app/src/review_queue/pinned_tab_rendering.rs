use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};
use qd_github::PullRequest;

use super::ReviewQueue;
use super::pin_button::{PinMark, render_pin_button};
use super::sidebar_rendering::{render_meta, row_frame};
use crate::theme;

/// The state ring before a placeholder's name, as large as a row's.
const PLACEHOLDER_RING_SIZE: f32 = 10.;
/// Space above the ring, so it sits level with the name.
const PLACEHOLDER_RING_TOP: f32 = 4.;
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
        row_frame(("pin-placeholder", pull_request.id), false)
            .debug_selector(move || format!("queue-pin-placeholder-{number}"))
            .cursor_default()
            .flex()
            .gap_2p5()
            .child(
                div().flex_none().pt(px(PLACEHOLDER_RING_TOP)).child(
                    div()
                        .size(px(PLACEHOLDER_RING_SIZE))
                        .rounded_full()
                        .border_2()
                        .border_color(theme::border_strong()),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::muted())
                            .truncate()
                            .child(format!(
                                "{}#{}",
                                pull_request.repo.full_name(),
                                pull_request.number
                            )),
                    )
                    .child(
                        div()
                            .debug_selector(move || {
                                format!(
                                    "queue-pin-note-{number} {}",
                                    placeholder_note(is_not_found)
                                )
                            })
                            .child(render_meta(placeholder_note(is_not_found))),
                    ),
            )
            .child(render_pin_button(pull_request.id, PinMark::Pinned, cx))
            .into_any_element()
    }

    /// The Pinned tab's note while nothing is pinned: how to pin.
    pub(super) fn render_pinned_hint() -> AnyElement {
        div()
            .debug_selector(|| "queue-pinned-hint".into())
            .px_4()
            .py_1p5()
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
