use gpui::{AnyElement, Context, FontWeight, IntoElement, div, prelude::*, px};
use qd_github::PullRequest;

use super::pull_request_detail::PullRequestDetail;
use crate::controls::{NumberFlow, Pill, TextTooltip};
use crate::markdown_view::is_openable;
use crate::theme;

/// Inner row height of the `M3 Slim` header (`41px` + `1px` bottom border = `42px`).
const HEADER_ROW_HEIGHT: f32 = 41.;
/// Maximum width of the right-aligned head branch chip.
const BRANCH_CHIP_MAX_WIDTH: f32 = 180.;

impl PullRequestDetail {
    /// `[CHG-005]` Locked-in `M3 Slim` `42px` sticky header: left-anchored
    /// `C2 Soft` mode pills, optional detached `Layer | Combined` switch,
    /// clickable `#number` + truncated title, optional state pill, and
    /// right-aligned branch chip above the `2px` activity progress line.
    pub(super) fn render_sticky_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pull_request = self.pull_request()?;
        let stack_switch = self.render_stack_mode_switch(cx);

        let row = div()
            .id("detail-header-row")
            .flex()
            .w_full()
            .min_w_0()
            .overflow_x_scroll()
            .items_center()
            .gap(px(8.))
            .h(px(HEADER_ROW_HEIGHT))
            .px(px(14.))
            .child(
                div()
                    .debug_selector(|| "review-header-tabs".into())
                    .flex_none()
                    .child(self.render_mode_pills(cx)),
            )
            .when_some(stack_switch, |row, switch| {
                row.child(header_divider()).child(switch)
            })
            .child(header_divider())
            .child(
                div()
                    .debug_selector(|| "review-header-title-space".into())
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.))
                    .child(Self::render_title_link(pull_request))
                    .children(Pill::pull_request_state(pull_request.state)),
            )
            .children(Self::render_branch_chip(pull_request));

        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .bg(theme::background())
                .border_b_1()
                .border_color(theme::border())
                .child(row)
                .children(self.render_progress_line())
                .into_any_element(),
        )
    }

    /// Monospace `#number` and single-line truncated title; clicking opens the
    /// pull request on GitHub, and hovering shows the full title and author.
    fn render_title_link(pull_request: &PullRequest) -> impl IntoElement {
        let id = pull_request.id;
        let url = pull_request.html_url.clone();
        let openable = is_openable(&url);
        let tip = if openable {
            format!(
                "{} · by {} (click to open on GitHub)",
                pull_request.title, pull_request.author.login
            )
        } else {
            format!("{} · by {}", pull_request.title, pull_request.author.login)
        };
        div()
            .id(("pull-request-title-link", id))
            .debug_selector(|| "pull-request-title-link".into())
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .max_w_full()
            .text_color(theme::text())
            .tooltip(TextTooltip::builder(tip))
            .when(openable, |link| {
                link.cursor_pointer()
                    .hover(|style| style.text_color(theme::accent()))
                    .on_click(move |_, _, cx| cx.open_url(&url))
            })
            .child(
                div()
                    .relative()
                    .top(px(0.5))
                    .flex_none()
                    .font_family(theme::MONO_FONT)
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .text_color(theme::muted())
                    .child(NumberFlow::label(format!("#{}", pull_request.number))),
            )
            .child(
                div()
                    .debug_selector(move || format!("pull-request-title-{id}-line"))
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(pull_request.title.clone()),
            )
    }

    /// Compact right-aligned monospace head branch chip with full `head → base`
    /// tooltip.
    fn render_branch_chip(pull_request: &PullRequest) -> Option<AnyElement> {
        let branches = pull_request.branches.as_ref()?;
        let tip = format!("{} → {}", branches.head_ref, branches.base_ref);
        Some(
            div()
                .id(("header-branches", pull_request.id))
                .debug_selector(|| "pull-request-branch-preview".into())
                .flex_none()
                .max_w(px(BRANCH_CHIP_MAX_WIDTH))
                .px(px(7.))
                .py(px(1.))
                .rounded(px(5.))
                .bg(theme::panel())
                .border_1()
                .border_color(theme::border())
                .font_family(theme::MONO_FONT)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme::muted())
                .truncate()
                .tooltip(TextTooltip::builder(tip))
                .child(branches.head_ref.clone())
                .into_any_element(),
        )
    }
}

/// Subtle `1px × 16px` vertical divider separating header control groups.
fn header_divider() -> impl IntoElement {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(16.))
        .bg(theme::border())
}
