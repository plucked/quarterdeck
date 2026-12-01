use gpui::{AnyElement, Context, FontWeight, div, prelude::*};

use super::ReviewQueue;
use crate::controls::{FoldChevron, FoldState, Pill, PillStyle};
use crate::theme;

impl ReviewQueue {
    /// The Opened group's header: its name, how many show, and a chevron;
    /// clicking it folds or unfolds the group.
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
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .cursor_pointer()
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(|queue, _, _, cx| queue.toggle_opened_group(cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Opened"),
            )
            .child(Pill::new(pull_requests.to_string(), PillStyle::Filled))
            .child(FoldChevron::new("opened-fold", FoldState::of(is_collapsed)))
            .into_any_element()
    }
}
