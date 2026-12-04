use gpui::{
    AnyElement, Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px,
};
use qd_cache::NoteDestination;

use super::action_panel::PanelAction;
use super::pull_request_detail::PullRequestDetail;
use super::side_panel_tab::SidePanelTab;
use crate::controls::{NumberFlow, ResizeEdge, ResizeHandle};
use crate::theme;

/// How narrow and how wide the side panel can be dragged.
const MIN_PANEL_WIDTH: f32 = 220.;
const MAX_PANEL_WIDTH: f32 = 640.;
/// Keep every tab readable at the narrowest panel width.
const TAB_COUNT_MIN_WIDTH: f32 = 280.;

impl PullRequestDetail {
    /// The panel beside the diff: unified `H1 Align` header matching the left
    /// queue sidebar's `73px` header height, followed by the active tab body.
    pub(super) fn render_side_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_files = !self.loaded_files().is_empty();
        div()
            .flex_none()
            .w(px(self.side_panel_width()))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::background())
            .text_sm()
            .child(self.render_side_panel_header(window, cx))
            .map(|panel| match self.review().tab {
                SidePanelTab::Files if has_files => panel.child(self.render_focus_drawer(cx)),
                SidePanelTab::Files => panel.child(self.render_files_pending()),
                SidePanelTab::Review => panel.child(self.render_review_panel(cx)),
                SidePanelTab::Actions => panel.child(self.render_actions_tab(cx)),
                SidePanelTab::Checks => panel.child(self.checks().clone()),
            })
    }

    /// The Files tab before there are files: loading, failed (the diff
    /// column says why), or a pull request without changed files.
    fn render_files_pending(&self) -> AnyElement {
        let text = match self.load_progress() {
            Some(_) => "Loading files…",
            None if self.load_failure().is_some() => "The files could not be loaded.",
            None => "No changed files.",
        };
        div()
            .flex_1()
            .p_3()
            .text_xs()
            .text_color(theme::muted())
            .child(text)
            .into_any_element()
    }

    /// The divider left of the side panel; dragging it resizes the panel.
    pub(super) fn render_side_panel_handle(&self, cx: &mut Context<Self>) -> ResizeHandle {
        let detail = cx.entity().downgrade();
        ResizeHandle::new(
            "side-panel-resize",
            ResizeEdge::Left,
            self.side_panel_width(),
            MIN_PANEL_WIDTH,
            MAX_PANEL_WIDTH,
            move |width, _, cx| {
                detail
                    .update(cx, |detail, cx| detail.set_side_panel_width(width, cx))
                    .ok();
            },
        )
    }

    /// `[CHG-002]` Unified `H1 Align` header (`padding: 8px 10px`, `gap: 6px`,
    /// `border-bottom: 1px`): Row 1 = equal-width `C2 Soft` tab pills, Row 2 =
    /// `28px` context row (Files search, Review GitHub/Local, Actions Merge/Close).
    fn render_side_panel_header(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tab = self.review().tab;
        let second_row: Option<AnyElement> = match tab {
            SidePanelTab::Files if !self.loaded_files().is_empty() => {
                Some(self.render_files_search_row(window, cx).into_any_element())
            }
            SidePanelTab::Review if self.can_review_on_github() => {
                Some(self.render_review_destination_bar(cx).into_any_element())
            }
            SidePanelTab::Actions if self.services().github.is_ok() => {
                Some(self.render_action_switch_bar(cx).into_any_element())
            }
            _ => None,
        };

        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(10.))
            .py(px(8.))
            .border_b_1()
            .border_color(theme::border())
            .child(self.render_side_panel_tabs(cx))
            .children(second_row)
    }

    /// Row 1 of the right panel header: equal-width `C2 Soft` tab pills.
    fn render_side_panel_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.review().tab;
        let show_counts = self.side_panel_width() >= TAB_COUNT_MIN_WIDTH;
        let file_count = self.loaded_files().len();
        let review_count = self
            .review()
            .comments
            .notes_to(self.active_destination())
            .count();
        let files_label = if self.focus_drawer.mode == qd_cache::FilesMode::Plan {
            "Guide"
        } else {
            "Files"
        };

        let tabs = [
            (
                SidePanelTab::Files,
                files_label,
                (show_counts && file_count > 0).then_some(file_count),
            ),
            (
                SidePanelTab::Review,
                "Review",
                (show_counts && review_count > 0).then_some(review_count),
            ),
            (SidePanelTab::Actions, "Actions", None),
            (SidePanelTab::Checks, "Checks", None),
        ];

        div()
            .id("side-panel-tabs")
            .flex()
            .items_center()
            .gap(px(4.))
            .children(tabs.into_iter().map(|(tab_id, label, count)| {
                let is_active = tab == tab_id;
                div()
                    .id(SharedString::from(format!("side-tab-{label}")))
                    .flex_1()
                    .min_w_0()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .border_1()
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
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
                        detail.show_side_panel_tab(tab_id, cx);
                    }))
                    .child(div().truncate().child(label))
                    .children(count.map(|n| {
                        div()
                            .relative()
                            .top(px(0.5))
                            .flex_none()
                            .text_size(px(10.5))
                            .line_height(px(14.))
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                theme::accent()
                            } else {
                                theme::subtle()
                            })
                            .child(NumberFlow::label(n.to_string()))
                    }))
            }))
    }

    /// `28px` segmented destination switch (`GitHub [N] | Local [N]`) inside the Review header.
    fn render_review_destination_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let destination = self.active_destination();
        let gh_count = self
            .review()
            .comments
            .notes_to(NoteDestination::GitHub)
            .count();
        let local_count = self
            .review()
            .comments
            .notes_to(NoteDestination::Local)
            .count();

        let render_opt = |id: &'static str,
                          label: &'static str,
                          count: usize,
                          target: NoteDestination,
                          cx: &mut Context<Self>| {
            let is_active = destination == target;
            div()
                .id(id)
                .flex_1()
                .h_full()
                .px(px(6.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .cursor_pointer()
                .text_size(px(11.5))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .when(is_active, |opt| {
                    opt.bg(theme::surface()).text_color(theme::text())
                })
                .when(!is_active, |opt| {
                    opt.text_color(theme::muted())
                        .hover(|style| style.text_color(theme::text()))
                })
                .on_click(cx.listener(move |detail, _, _, cx| {
                    if detail.review().tab == SidePanelTab::Review && detail.can_review_on_github()
                    {
                        detail.set_comment_destination(target, cx);
                    }
                }))
                .child(label)
                .when(count > 0, |opt| {
                    opt.child(
                        div()
                            .relative()
                            .top(px(0.5))
                            .flex_none()
                            .text_size(px(10.5))
                            .line_height(px(14.))
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                theme::accent()
                            } else {
                                theme::subtle()
                            })
                            .child(NumberFlow::label(count.to_string())),
                    )
                })
        };

        div()
            .id("review-destination-tabs")
            .h(px(28.))
            .p(px(2.))
            .rounded(px(6.))
            .bg(theme::background())
            .border_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .gap(px(2.))
            .child(render_opt(
                "review-dest-github",
                "GitHub",
                gh_count,
                NoteDestination::GitHub,
                cx,
            ))
            .child(render_opt(
                "review-dest-local",
                "Local",
                local_count,
                NoteDestination::Local,
                cx,
            ))
    }

    /// `28px` segmented action switch (`Merge | Close`) inside the Actions header.
    fn render_action_switch_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.action_panel().map(|panel| panel.action);

        let render_opt = |id: &'static str,
                          label: &'static str,
                          action: PanelAction,
                          cx: &mut Context<Self>| {
            let is_active = selected == Some(action);
            div()
                .id(id)
                .flex_1()
                .h_full()
                .px(px(6.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(11.5))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .when(is_active, |opt| {
                    opt.bg(theme::surface()).text_color(theme::text())
                })
                .when(!is_active, |opt| {
                    opt.text_color(theme::muted())
                        .hover(|style| style.text_color(theme::text()))
                })
                .on_click(cx.listener(move |detail, _, _, cx| {
                    if detail.review().tab == SidePanelTab::Actions
                        && !detail
                            .action_panel()
                            .is_some_and(|panel| panel.action == action)
                    {
                        detail.toggle_action_panel(action, cx);
                    }
                }))
                .child(label)
        };

        div()
            .id("action-tabs")
            .h(px(28.))
            .p(px(2.))
            .rounded(px(6.))
            .bg(theme::background())
            .border_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .gap(px(2.))
            .child(render_opt("action-merge", "Merge", PanelAction::Merge, cx))
            .child(render_opt("action-close", "Close", PanelAction::Close, cx))
    }
}
