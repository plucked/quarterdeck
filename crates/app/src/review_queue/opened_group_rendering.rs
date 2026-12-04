use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

use super::ReviewQueue;
use crate::controls::{FoldChevron, FoldState, NumberFlow};
use crate::theme;

impl ReviewQueue {
    /// Quiet uppercase Opened section header: label, count, and chevron.
    pub(super) fn render_opened_header(
        pull_requests: usize,
        is_collapsed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("opened-header")
            .debug_selector(|| "queue-opened-header".into())
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(|queue, _, _, cx| queue.toggle_opened_group(cx)))
            .child(
                div()
                    .flex_none()
                    .text_size(px(10.5))
                    .line_height(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::subtle())
                    .child("OPENED"),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(10.5))
                    .line_height(px(14.))
                    .text_color(theme::subtle())
                    .child(NumberFlow::label(pull_requests.to_string())),
            )
            .child(div().flex_1())
            .child(FoldChevron::new("opened-fold", FoldState::of(is_collapsed)))
            .into_any_element()
    }
}
