use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px, svg,
};

use super::ReviewQueue;
use super::open_target::OpenTarget;
use super::sidebar_rendering::card_row_frame;
use super::tab_target::TabTarget;
use crate::theme;

impl ReviewQueue {
    /// Slim 28px search input with leading magnifying-glass icon under the tabs.
    pub(super) fn render_search_field(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_focused = self.search_input().read(cx).is_focused(window);
        let has_query = !self.search_input().read(cx).text().is_empty();
        div()
            .debug_selector(|| "queue-search-field".into())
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
                cx.listener(|queue, _, window, cx| queue.search_input().read(cx).focus(window)),
            )
            .child(
                svg()
                    .path("icons/search.svg")
                    .flex_none()
                    .size(px(12.))
                    .text_color(theme::subtle()),
            )
            .child(div().flex_1().min_w_0().child(self.search_input().clone()))
            .when(has_query, |box_el| {
                box_el.child(
                    div()
                        .id("clear-queue-search")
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
                        .on_click(cx.listener(|queue, _, window, cx| {
                            queue
                                .search_input()
                                .update(cx, |input, cx| input.set_text(String::new(), cx));
                            queue.search_input().read(cx).focus(window);
                        }))
                        .child("×"),
                )
            })
    }

    /// A "Show owner/name#12 in To review" row inside the search target card.
    pub(super) fn render_tab_target_row(
        index: usize,
        target: &TabTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        card_row_frame(("tab-target", index), false)
            .debug_selector(move || format!("queue-tab-target-{index}"))
            .px(px(10.))
            .py(px(7.))
            .flex()
            .items_center()
            .gap(px(7.))
            .on_click(cx.listener(move |queue, _, window, cx| {
                queue.show_tab_target(index, window, cx);
            }))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme::accent())
                    .child("→"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent())
                    .child(SharedString::from(target.label())),
            )
            .into_any_element()
    }

    /// An "Open owner/name#123" row inside the search target card.
    pub(super) fn render_open_target_row(
        index: usize,
        target: &OpenTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        card_row_frame(("open-target", index), false)
            .debug_selector(move || format!("queue-open-target-{index}"))
            .px(px(10.))
            .py(px(7.))
            .flex()
            .items_center()
            .gap(px(7.))
            .on_click(cx.listener(move |queue, _, window, cx| {
                queue.open_target_at(index, window, cx);
            }))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme::accent())
                    .child("→"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent())
                    .child(SharedString::from(format!("Open {}", target.label()))),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child("from GitHub"),
            )
            .into_any_element()
    }

    /// The note of a tab with nothing at all to show for the typed search.
    pub(super) fn render_no_matches(&self) -> AnyElement {
        div()
            .debug_selector(|| "queue-no-matches".into())
            .px(px(10.))
            .py(px(10.))
            .text_xs()
            .text_color(theme::subtle())
            .child(SharedString::from(format!(
                "No pull requests match “{}”",
                self.search.query().text()
            )))
            .into_any_element()
    }
}
