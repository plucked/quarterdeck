use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*};

use super::ReviewQueue;
use super::open_target::OpenTarget;
use super::sidebar_rendering::row_frame;
use super::tab_target::TabTarget;
use crate::theme;

impl ReviewQueue {
    /// The search field under the tabs.
    pub(super) fn render_search_field(&self) -> impl IntoElement {
        div()
            .debug_selector(|| "queue-search-field".into())
            .px_3()
            .child(self.search_input().clone())
    }

    /// A "Show owner/name#12 in To review" row: switches to that tab and
    /// selects the pull request the query names there.
    pub(super) fn render_tab_target_row(
        index: usize,
        target: &TabTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        row_frame(("tab-target", index), false)
            .debug_selector(move || format!("queue-tab-target-{index}"))
            .flex()
            .items_center()
            .gap_2()
            .on_click(cx.listener(move |queue, _, window, cx| {
                queue.show_tab_target(index, window, cx);
            }))
            .child(div().flex_none().text_color(theme::accent()).child("→"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent())
                    .child(SharedString::from(target.label())),
            )
            .into_any_element()
    }

    /// An "Open owner/name#123" row: fetches that pull request from GitHub
    /// (merged and closed ones too) and shows it.
    pub(super) fn render_open_target_row(
        index: usize,
        target: &OpenTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        row_frame(("open-target", index), false)
            .debug_selector(move || format!("queue-open-target-{index}"))
            .flex()
            .items_center()
            .gap_2()
            .on_click(cx.listener(move |queue, _, window, cx| {
                queue.open_target_at(index, window, cx);
            }))
            .child(div().flex_none().text_color(theme::accent()).child("→"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent())
                    .child(SharedString::from(format!("Open {}", target.label()))),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme::subtle())
                    .child("from GitHub"),
            )
            .into_any_element()
    }

    /// The note of a tab with nothing at all to show for the typed search.
    pub(super) fn render_no_matches(&self) -> AnyElement {
        div()
            .debug_selector(|| "queue-no-matches".into())
            .px_4()
            .py_1p5()
            .text_xs()
            .text_color(theme::subtle())
            .child(SharedString::from(format!(
                "No pull requests match “{}”",
                self.search.query().text()
            )))
            .into_any_element()
    }
}
