//! `[CHG-005]` Mode pills (`Summary | Diff | Guided | Brief`) and detached
//! `Layer | Combined` stack switch for the `M3 Slim` sticky header.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use qd_cache::StackReviewMode;

use super::detail_mode::DetailMode;
use super::pull_request_detail::PullRequestDetail;
use super::review_target::ReviewTarget;
use crate::controls::TextTooltip;
use crate::theme;

/// Height of the mode pills and detached stack switch in the `42px` slim bar.
const PILL_HEIGHT: f32 = 24.;

impl PullRequestDetail {
    /// The four views of the main column styled with the shared `C2 Soft`
    /// active pill treatment so left, middle, and right pane headers speak the
    /// same visual language.
    pub(super) fn render_mode_pills(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.brief().mode;
        let modes = [
            (DetailMode::Summary, "Summary"),
            (DetailMode::Diff, "Diff"),
            (DetailMode::GuidedReview, "Guided"),
            (DetailMode::Brief, "Brief"),
        ];
        div()
            .id("detail-mode")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .children(modes.into_iter().map(|(mode, label)| {
                let is_active = shown == mode;
                div()
                    .id(SharedString::from(format!("detail-mode-{label}")))
                    .flex_none()
                    .h(px(PILL_HEIGHT))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .text_size(px(11.5))
                    .line_height(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(is_active, |pill| {
                        pill.bg(theme::pill_active_bg())
                            .border_color(theme::pill_active_border())
                            .text_color(theme::text())
                    })
                    .when(!is_active, |pill| {
                        pill.border_color(gpui::transparent_black())
                            .text_color(theme::muted())
                            .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
                    })
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        detail.select_detail_mode(mode, cx);
                    }))
                    .child(label)
            }))
    }

    /// Detached `Layer | Combined` switch for a stacked pull request while a
    /// diff view shows, `None` otherwise. Its tooltip holds the range, loading
    /// and failure details; layer navigation belongs to the sidebar.
    pub(super) fn render_stack_mode_switch(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_review_stack() || !self.brief().mode.shows_diff() {
            return None;
        }
        let mode = self.review_mode();
        let hint = match (self.target(), self.stack_error()) {
            (_, Some(error)) => format!("Combined review unavailable: {error}"),
            (ReviewTarget::AwaitingStack, _) => "Waiting for the stack's layers…".to_owned(),
            (ReviewTarget::Combined(range), _) => format!(
                "Layers {}–{} · #{} to #{} · ⇧-click a layer in the sidebar to move the start",
                range.first_index + 1,
                range.last_index + 1,
                range.first_number,
                range.last_number,
            ),
            (ReviewTarget::Layer, _) => {
                "Review this layer or combine it with the layers below. Shortcut: c".to_owned()
            }
        };
        let options = [
            (StackReviewMode::Layer, "Layer"),
            (StackReviewMode::Combined, "Combined"),
        ];
        Some(
            div()
                .id("stack-review-context")
                .flex_none()
                .flex()
                .items_center()
                .gap(px(1.))
                .h(px(PILL_HEIGHT))
                .p(px(2.))
                .rounded(px(6.))
                .bg(theme::panel())
                .border_1()
                .border_color(theme::border())
                .tooltip(TextTooltip::builder(hint))
                .children(options.into_iter().map(|(option, label)| {
                    let is_active = mode == option;
                    div()
                        .id(SharedString::from(format!("stack-review-mode-{label}")))
                        .flex_none()
                        .h_full()
                        .px(px(7.))
                        .flex()
                        .items_center()
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .when(is_active, |item| {
                            item.bg(theme::surface()).text_color(theme::text())
                        })
                        .when(!is_active, |item| {
                            item.text_color(theme::muted())
                                .hover(|style| style.text_color(theme::text()))
                        })
                        .on_click(cx.listener(move |detail, _, _, cx| {
                            detail.set_review_mode(option, cx);
                        }))
                        .child(label)
                }))
                .into_any_element(),
        )
    }
}
