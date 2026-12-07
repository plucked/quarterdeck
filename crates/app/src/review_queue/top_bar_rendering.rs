use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, ClickEvent, Context, FontWeight, IntoElement, Transformation,
    div, percentage, prelude::*, px, relative, svg,
};
use qd_cache::PanelVisibility;

use super::ReviewQueue;
use super::panel_toggle::{PanelEdge, PanelToggle};
use super::refresh_budget_display::format_usage_tooltip;
use super::refresh_status::RefreshStatus;
use crate::app_update::AppUpdater;
use crate::controls::{Button, TextTooltip, dot_pulse, reduce_motion};
use crate::display_text::unix_now;
use crate::pull_request_detail::PullRequestDetail;
use crate::theme;

/// Period of one 360-degree turn of the GitHub sync icon while refreshing.
const SYNC_SPIN_PERIOD: Duration = Duration::from_millis(900);

/// Height of one native macOS traffic light.
pub const TRAFFIC_LIGHT_HEIGHT: f32 = 14.;
/// Height of the bar, with 7 px above and below the traffic lights.
pub const TOP_BAR_HEIGHT: f32 = TRAFFIC_LIGHT_HEIGHT + 14.;
/// Room left of the bar's content for the traffic lights.
const TRAFFIC_LIGHTS_WIDTH: f32 = 84.;
/// The name in the middle of the bar.
const APP_TITLE: &str = "Quarterdeck";

impl ReviewQueue {
    /// The bar across the top of the window, in place of the system title
    /// bar: the sidebar toggle and refresh on the left, the app's name in the
    /// middle, and on the right the restart into a ready update (when there
    /// is one) and the side panel toggle. Its empty parts drag the window.
    /// A double click zooms it.
    pub(super) fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = self.detail().read(cx);
        let is_side_panel_shown = detail.is_side_panel_shown();
        let has_pull_request = detail.has_pull_request();
        let activity = detail.render_activity_indicator();
        let updater = AppUpdater::global(cx);
        let ready_version = updater
            .read(cx)
            .ready_update()
            .map(|ready| ready.release.version);
        div()
            .id("top-bar")
            .relative()
            .flex_none()
            .h(px(TOP_BAR_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .pl(px(TRAFFIC_LIGHTS_WIDTH))
            .pr_2()
            .bg(theme::sidebar())
            .border_b_1()
            .border_color(theme::border())
            // A double click on an empty part does what the system title bar would.
            .on_click(|event: &ClickEvent, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .line_height(px(TRAFFIC_LIGHT_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::muted())
                    .child(
                        div()
                            .relative()
                            .child(APP_TITLE)
                            .children(activity.map(|indicator| {
                                // The app name stays centered as the indicator comes and goes.
                                div()
                                    .absolute()
                                    .left(relative(1.))
                                    .top_0()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .ml_1()
                                    .child(indicator)
                            })),
                    ),
            )
            .child(
                PanelToggle::new(
                    "toggle-sidebar",
                    PanelEdge::Left,
                    self.sidebar_visibility() == PanelVisibility::Shown,
                )
                .on_click(cx.listener(|queue, _, _, cx| queue.toggle_sidebar(cx))),
            )
            .child(self.render_refresh_button(cx))
            .child(div().flex_1())
            .children(ready_version.map(|version| {
                Button::new(
                    "restart-to-update",
                    format!("Restart to update to {version}"),
                )
                .primary()
                .compact()
                .on_click(move |_, _, cx| updater.update(cx, AppUpdater::restart_to_update))
            }))
            .child(Self::render_focus_mode_toggle(false, !has_pull_request, cx))
            .child(
                PanelToggle::new("toggle-side-panel", PanelEdge::Right, is_side_panel_shown)
                    .disabled(!has_pull_request)
                    .on_click(cx.listener(|queue, _, _, cx| {
                        queue
                            .detail()
                            .update(cx, PullRequestDetail::toggle_file_tree);
                    })),
            )
    }

    /// `[CHG-007]` Animated GitHub refresh pill: `[GitHub] Refresh` at rest,
    /// morphing to an accent-tinted `[Spinning Sync] Syncing…` pill with a
    /// live left-to-right progress fill while active, and showing a warning `!`
    /// icon with error tooltip if a sync had a problem.
    fn render_refresh_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_refreshing = matches!(self.refresh_status(), RefreshStatus::Refreshing);
        let problem = self.sync_problem();
        let has_problem = !is_refreshing && problem.is_some();
        let progress_fraction = if is_refreshing {
            self.refresh_progress().map(super::refresh_progress::RefreshProgress::fraction)
        } else {
            None
        };
        let progress_counts = if is_refreshing {
            self.refresh_progress().map(super::refresh_progress::RefreshProgress::snapshot)
        } else {
            None
        };
        let now = u64::try_from(unix_now().max(0)).unwrap_or_default();
        let usage_tip = self
            .github_api_usage()
            .and_then(|snapshot| format_usage_tooltip(snapshot, now));
        let tip = match (is_refreshing, problem.as_deref(), usage_tip.as_deref()) {
            (true, _, Some(usage)) => {
                let heading = progress_counts.map_or_else(
                    || "Refreshing from GitHub…".to_owned(),
                    |(done, total)| format!("Refreshing from GitHub… ({done}/{total})"),
                );
                format!("{heading}\n\n{usage}")
            }
            (true, _, None) => progress_counts.map_or_else(
                || "Refreshing from GitHub…".to_owned(),
                |(done, total)| format!("Refreshing from GitHub… ({done}/{total})"),
            ),
            (false, Some(problem), Some(usage)) => {
                format!("{problem}\nClick or press ⌘R to retry\n\n{usage}")
            }
            (false, Some(problem), None) => format!("{problem}\nClick or press ⌘R to retry"),
            (false, None, Some(usage)) => format!("Refresh from GitHub (⌘R)\n\n{usage}"),
            (false, None, None) => "Refresh from GitHub (⌘R)".to_owned(),
        };

        div()
            .id("refresh")
            .relative()
            .overflow_hidden()
            .group("github-refresh")
            .h(px(22.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .flex()
            .items_center()
            .gap(px(5.))
            .cursor_pointer()
            .text_size(px(11.5))
            .line_height(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .tooltip(TextTooltip::builder(tip))
            .when(is_refreshing, |button| {
                button
                    .bg(theme::pill_active_bg())
                    .border_color(theme::pill_active_border())
                    .text_color(theme::text())
            })
            .when(has_problem, |button| {
                button
                    .bg(theme::warning_pill_bg())
                    .border_color(theme::warning_pill_border())
                    .text_color(theme::text())
                    .hover(|style| style.bg(theme::hover()))
            })
            .when(!is_refreshing && !has_problem, |button| {
                button
                    .border_color(gpui::transparent_black())
                    .text_color(theme::muted())
                    .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
            })
            .on_click(cx.listener(|queue, _, _, cx| {
                cx.stop_propagation();
                queue.refresh(cx);
            }))
            .children(progress_fraction.map(|fraction| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(fraction))
                    .bg(theme::refresh_progress_bg())
            }))
            .child(render_refresh_icon(is_refreshing, has_problem))
            .child(if is_refreshing { "Syncing…" } else { "Refresh" })
            .when(has_problem, |button| {
                button.child(
                    svg()
                        .path("icons/warning.svg")
                        .flex_none()
                        .size(px(12.))
                        .text_color(theme::warning()),
                )
            })
    }
}

fn render_refresh_icon(is_refreshing: bool, has_problem: bool) -> gpui::AnyElement {
    if is_refreshing {
        let icon = svg()
            .path("icons/sync.svg")
            .flex_none()
            .size(px(12.))
            .text_color(theme::accent());
        if reduce_motion() {
            icon.with_animation("github-refresh-pulse", dot_pulse(), Styled::opacity)
                .into_any_element()
        } else {
            icon.with_animation(
                "github-refresh-spin",
                Animation::new(SYNC_SPIN_PERIOD).repeat(),
                |icon, delta| icon.with_transformation(Transformation::rotate(percentage(delta))),
            )
            .into_any_element()
        }
    } else {
        svg()
            .path("icons/github.svg")
            .flex_none()
            .size(px(12.))
            .text_color(if has_problem {
                theme::text()
            } else {
                theme::muted()
            })
            .group_hover("github-refresh", |style| style.text_color(theme::text()))
            .into_any_element()
    }
}
