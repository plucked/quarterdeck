use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, Window, div, prelude::*, px, svg,
};
use qd_cache::FilesMode;

use super::open_drawer::OpenDrawer;
use super::pull_request_detail::PullRequestDetail;
use super::search_scope::SearchScope;
use super::viewed_mark_destination::ViewedMarkDestination;
use crate::controls::{Button, NumberFlow, ProgressBar, TextTooltip};
use crate::theme;
use crate::viewed_mark_sync::ViewedMarkSync;

impl PullRequestDetail {
    /// Files tab shell: `V2 Edge` viewed strip, optional Filter/Prompt drawer,
    /// file tree or search results, and quiet footer. (The search row lives in
    /// the unified `H1 Align` top header.)
    pub(super) fn render_focus_drawer(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.render_viewed_edge_strip(cx))
            .map(|pane| match self.focus_drawer.open {
                OpenDrawer::Closed => pane,
                OpenDrawer::Filters => pane.child(self.render_filter_controls(cx)),
                OpenDrawer::PromptFilter => pane.child(self.render_prompt_filter_drawer(cx)),
            })
            .child(match self.focus_drawer.mode {
                FilesMode::Tree if !self.file_tree.search.query.trim().is_empty() => {
                    self.render_search_results(cx)
                }
                FilesMode::Tree => self.render_tree_body(cx),
                FilesMode::Plan
                    if self.brief().mode == super::detail_mode::DetailMode::GuidedReview
                        && self
                            .current_smart_filter()
                            .is_none_or(|state| state.filter.is_none()) =>
                {
                    Self::render_guided_navigation_placeholder()
                }
                FilesMode::Plan => self.render_walkthrough(cx),
            })
            .child(self.render_files_footer(cx))
            .into_any_element()
    }

    /// `[CHG-002]` Row 2 of the right panel header on `Files`: slim 28px search
    /// input with inline `Paths`/`Code` scope pill, plus `28×28` Filter (with
    /// active accent dot) and AI Prompt buttons.
    pub(super) fn render_files_search_row(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_focused = self.focus_drawer.input.read(cx).is_focused(window);
        let has_query = !self.file_tree.search.query.is_empty();
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .pl(px(8.))
                    .pr(px(4.))
                    .rounded(px(6.))
                    .bg(theme::background())
                    .border_1()
                    .border_color(if is_focused {
                        theme::accent()
                    } else {
                        theme::border()
                    })
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|detail, _, window, cx| {
                            detail.focus_drawer.input.read(cx).focus(window);
                        }),
                    )
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .flex_none()
                            .size(px(12.))
                            .text_color(theme::subtle()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.focus_drawer.input.clone()),
                    )
                    .when(has_query, |box_el| {
                        box_el.child(
                            div()
                                .id("clear-file-search")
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
                                .on_click(cx.listener(|detail, _, window, cx| {
                                    detail.focus_drawer.input.update(cx, |input, cx| {
                                        input.set_text(String::new(), cx);
                                    });
                                    detail.focus_drawer.input.read(cx).focus(window);
                                }))
                                .child("×"),
                        )
                    })
                    .child(self.render_search_scope_pill(cx)),
            )
            .child(self.render_filters_toggle_button(cx))
            .child(self.render_prompt_filter_toggle_button(cx))
    }

    /// Inline clickable `Paths` / `Code` pill inside the Files search box.
    fn render_search_scope_pill(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self.file_tree.search.scope;
        let is_paths = scope == SearchScope::Paths;
        let next_scope = match scope {
            SearchScope::Paths => SearchScope::Contents,
            SearchScope::Contents => SearchScope::Paths,
        };
        let scope_tip = if is_paths {
            "Searching file paths — click to search code contents"
        } else {
            "Searching code contents — click to search file paths"
        };
        div()
            .id("search-scope")
            .debug_selector(|| "search-scope".into())
            .flex_none()
            .h(px(20.))
            .px(px(6.))
            .rounded(px(4.))
            .border_1()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(10.5))
            .line_height(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .tooltip(TextTooltip::builder(scope_tip))
            .when(is_paths, |pill| {
                pill.bg(theme::panel())
                    .border_color(theme::border())
                    .text_color(theme::muted())
                    .hover(|s| {
                        s.border_color(theme::border_strong())
                            .text_color(theme::text())
                    })
            })
            .when(!is_paths, |pill| {
                pill.bg(theme::scope_code_bg())
                    .border_color(theme::scope_code_border())
                    .text_color(theme::accent())
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |detail, _, _, cx| {
                detail.set_file_search_scope(next_scope, cx);
            }))
            .child(scope.label())
    }

    /// `28×28` Kind/Type filter drawer toggle with active accent dot.
    fn render_filters_toggle_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_chips = self.file_tree().has_chips_set();
        let active = self.focus_drawer.open == OpenDrawer::Filters || has_chips;
        drawer_toggle_chrome(
            "files-filters-toggle",
            "icons/filter.svg",
            "Filters: Kind and Type",
            active,
        )
        .on_click(cx.listener(|detail, _, _, cx| detail.toggle_filters_drawer(cx)))
        .when(has_chips, |button| {
            button.child(
                div()
                    .absolute()
                    .top(px(4.))
                    .right(px(4.))
                    .size(px(5.))
                    .rounded_full()
                    .bg(theme::accent()),
            )
        })
    }

    /// `28×28` AI prompt filter drawer toggle.
    fn render_prompt_filter_toggle_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.focus_drawer.open == OpenDrawer::PromptFilter
            || self.prompt_filter.is_running()
            || self.prompt_filter.has_result();
        drawer_toggle_chrome(
            "files-prompt-filter-toggle",
            "icons/sparkle.svg",
            "Filter with prompt",
            active,
        )
        .on_click(cx.listener(|detail, _, window, cx| {
            detail.toggle_prompt_filter_drawer(window, cx);
        }))
    }

    /// `[CHG-003]` `V2 Edge` viewed strip: single compact row (`viewed/total`
    /// left, `Hide viewed` + quiet `↺` reset right) over a full-bleed `2px`
    /// edge progress track that doubles as the separator above the file tree.
    fn render_viewed_edge_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let viewed = self.file_review().viewed_count();
        let total = self.loaded_files().len();
        let fraction = f32::from(u16::try_from(viewed).unwrap_or(u16::MAX))
            / f32::from(u16::try_from(total.max(1)).unwrap_or(u16::MAX));

        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .py(px(5.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::muted())
                            .child(NumberFlow::new(
                                "viewed-count",
                                format!("{viewed}/{total} viewed"),
                            )),
                    )
                    .child(div().flex_1())
                    .child(self.render_hide_viewed_switch(cx))
                    .when(viewed > 0, |row| {
                        row.child(
                            div()
                                .id("reset-viewed")
                                .group("reset-viewed")
                                .flex_none()
                                .size(px(22.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.))
                                .cursor_pointer()
                                .tooltip(TextTooltip::builder(
                                    "Reset viewed for every loaded file, including filtered files",
                                ))
                                .hover(|style| style.bg(theme::hover()))
                                .on_click(cx.listener(|detail, _, _, cx| {
                                    detail.reset_viewed_files(cx);
                                }))
                                .child(
                                    svg()
                                        .path("icons/reset.svg")
                                        .size(px(12.))
                                        .text_color(theme::subtle())
                                        .group_hover("reset-viewed", |s| {
                                            s.text_color(theme::text())
                                        }),
                                ),
                        )
                    }),
            )
            .child(
                ProgressBar::new(
                    "files-viewed-progress",
                    fraction,
                    theme::border(),
                    theme::success(),
                )
                .edge(2.),
            )
            .children(
                self.render_viewed_sync_error(cx)
                    .map(|warning| div().px(px(10.)).pt(px(4.)).child(warning)),
            )
    }

    /// One quiet line under the viewed strip while marks of the shown pull
    /// request could not be sent to GitHub.
    fn render_viewed_sync_error(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let scope = self.review_scope()?;
        let pull_request = match self.viewed_mark_destination(scope, cx) {
            ViewedMarkDestination::AlsoGitHub { pull_request, .. } => pull_request,
            ViewedMarkDestination::SettingOff
            | ViewedMarkDestination::Offline
            | ViewedMarkDestination::CombinedReview
            | ViewedMarkDestination::NotShown => return None,
        };
        let error = ViewedMarkSync::error_for(cx, &pull_request)?;
        Some(
            div()
                .text_xs()
                .text_color(theme::danger())
                .child(viewed_sync_warning(error)),
        )
    }

    /// Counts, folding, content coverage and Undo stay in the footer.
    fn render_files_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (shown, total) = self.file_tree().shown_of_total();
        let compact = self.side_panel_width() < 300.;
        let count_label = match (compact, shown == total) {
            (true, true) => format!("{shown} files"),
            (true, false) => format!("{shown}/{total}"),
            (false, _) => format!("{shown}/{total} files"),
        };
        div()
            .flex_none()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(theme::border())
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .text_color(theme::subtle())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("files-count-hint")
                            .flex_1()
                            .min_w_0()
                            .tooltip(TextTooltip::builder(format!(
                                "{shown} of {total} changed files match the current filters"
                            )))
                            .child(NumberFlow::label(count_label)),
                    )
                    .when(!self.viewed_undo.is_empty(), |row| {
                        row.child(
                            Button::new(
                                "undo-viewed",
                                if compact { "Undo" } else { "Undo viewed" },
                            )
                            .ghost()
                            .on_click(cx.listener(|detail, _, _, cx| detail.undo_viewed_files(cx))),
                        )
                    })
                    .when(
                        self.focus_drawer.mode == FilesMode::Tree
                            && self.file_tree.search.query.trim().is_empty(),
                        |row| row.children(self.render_fold_all_button(cx)),
                    ),
            )
            .when(
                self.file_tree.search.scope == SearchScope::Contents
                    && self.focus_drawer.content_started,
                |footer| footer.child(self.render_search_coverage(cx)),
            )
    }

    /// Partial results stay explicitly partial; Retry waits for a throttling deadline.
    fn render_search_coverage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let drawer = &self.focus_drawer;
        let checked = drawer.indexed + drawer.skipped + drawer.failed;
        let total = self.loaded_files().len();
        let loading = drawer.content_task.is_some();
        let incomplete = checked < total || drawer.failed > 0;
        let status = if loading {
            "Loading"
        } else if incomplete {
            "Partial results"
        } else {
            "Searched"
        };
        div()
            .id("search-coverage")
            .flex()
            .flex_col()
            .gap_1()
            .tooltip(TextTooltip::builder(
                drawer.content_error.clone().unwrap_or_else(|| {
                    "Complete file contents at the loaded revision; binary files and files over 8 MB are unavailable."
                        .into()
                }),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(NumberFlow::label(format!("{status} · {checked}/{total} files"))),
                    )
                    .when(!loading && incomplete, |row| {
                        row.child(
                            Button::new("retry-content-search", "Retry")
                                .ghost()
                                .disabled(drawer.retry_task.is_some())
                                .on_click(
                                    cx.listener(|detail, _, _, cx| detail.retry_content_search(cx)),
                                ),
                        )
                    }),
            )
            .child(div().child(NumberFlow::label(format!(
                "{} text · {} unavailable · {} failed",
                drawer.indexed, drawer.skipped, drawer.failed
            ))))
            .when(drawer.retry_task.is_some(), |footer| {
                footer.child("GitHub asked to wait before retrying.")
            })
    }
}

/// Shared `28×28` icon toggle chrome for the Files search row (`Filter` and `Sparkle`).
fn drawer_toggle_chrome(
    id: &'static str,
    icon_path: &'static str,
    tooltip: &'static str,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(id)
        .relative()
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .cursor_pointer()
        .tooltip(TextTooltip::builder(tooltip))
        .when(active, |button| {
            button
                .bg(theme::pill_active_bg())
                .border_color(theme::pill_active_border())
        })
        .when(!active, |button| {
            button
                .bg(theme::background())
                .border_color(theme::border())
                .hover(|style| style.bg(theme::hover()))
        })
        .child(
            svg()
                .path(icon_path)
                .size(px(14.))
                .text_color(if active {
                    theme::accent()
                } else {
                    theme::muted()
                })
                .when(!active, |icon| {
                    icon.group_hover(id, |style| style.text_color(theme::text()))
                }),
        )
}

/// The warning for viewed marks GitHub did not take, naming the switch
/// that stops sending them; one period after the error, never two.
fn viewed_sync_warning(error: &str) -> String {
    let error = error.trim_end().trim_end_matches('.');
    format!(
        "Viewed marks not sent to GitHub: {error}. Settings → GitHub → Viewed files turns this off."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The error reads as one sentence whether or not it ends in a period.
    #[test]
    fn warning_ends_the_error_with_one_period() {
        let expected = "Viewed marks not sent to GitHub: no access. Settings → GitHub → Viewed files turns this off.";
        assert_eq!(viewed_sync_warning("no access"), expected);
        assert_eq!(viewed_sync_warning("no access."), expected);
    }
}
