use std::ops::Range;

use gpui::{AnyElement, Context, IntoElement, div, prelude::*, px, uniform_list};
use qd_studio::{AgentProgress, ClaudeModel};

use super::prompt_filter_start::PromptFilterStart;
use super::pull_request_detail::PullRequestDetail;
use crate::controls::{
    Button, FilePathLabel, PulsingStatus, SectionLabel, SegmentedControl, TextTooltip, view_option,
};
use crate::count_as_f32::count_as_f32;
use crate::display_text::counted;
use crate::scrollbar::{ScrollbarTarget, VerticalScrollbar};
use crate::theme;

/// The height of one match row: the path, and the reason under it.
const MATCH_ROW_HEIGHT: f32 = 40.;
/// How many match rows show before the list scrolls; hundreds of matches
/// are possible on a huge pull request, and the drawer must leave room for
/// the files below it.
const MAX_SHOWN_MATCH_ROWS: usize = 6;
/// How faint a match row is once its file is viewed.
const VIEWED_MATCH_OPACITY: f32 = 0.5;

impl PullRequestDetail {
    /// The prompt filter drawer, top to bottom: the instruction, the model,
    /// Filter with the hint why it is off when it is not obvious, the run's
    /// progress, the last failure, and the result waiting for the reviewer.
    pub(super) fn render_prompt_filter_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.prompt_filter;
        let start = self.prompt_filter_start_decision();
        div()
            .id("prompt-filter-drawer")
            .flex_none()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::border())
            .child(SectionLabel::new("Filter with prompt"))
            .child(
                div()
                    .min_w_0()
                    .child(self.focus_drawer.prompt_input.clone()),
            )
            .children(state.instruction.error().map(render_error_line))
            .child(self.render_prompt_filter_models(cx))
            .child(
                div().flex().child(
                    Button::new("prompt-filter-run", "Filter")
                        .primary()
                        .disabled(start != PromptFilterStart::Start)
                        .on_click(cx.listener(|detail, _, _, cx| detail.start_prompt_filter(cx))),
                ),
            )
            .children(start.hint().map(|hint| {
                div()
                    .min_w_0()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(hint)
            }))
            .when(state.is_running(), |drawer| {
                drawer.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(PulsingStatus::new(
                            "prompt-filter-progress",
                            progress_label(state.progress),
                        ))
                        .child(
                            Button::new("prompt-filter-cancel", "Cancel")
                                .ghost()
                                .on_click(
                                    cx.listener(|detail, _, _, cx| detail.cancel_prompt_filter(cx)),
                                ),
                        ),
                )
            })
            .children(state.error.clone().map(render_error_line))
            .children(self.render_prompt_filter_result(cx))
    }

    /// One option per model, the picked one selected; picking it is remembered.
    fn render_prompt_filter_models(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = cx.entity().downgrade();
        let picked = self.prompt_filter.model;
        ClaudeModel::ALL.into_iter().fold(
            SegmentedControl::new("prompt-filter-model").fill_width(),
            |control, model| {
                control.option(
                    model.label(),
                    model == picked,
                    view_option(&detail, model, Self::set_prompt_filter_model),
                )
            },
        )
    }

    /// The summary, the matches in a bounded list, and Mark N viewed / Dismiss.
    fn render_prompt_filter_result(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let result = self.prompt_filter.result.as_ref()?;
        let markable = self.prompt_filter_markable();
        let shown_rows = result.matches.len().min(MAX_SHOWN_MATCH_ROWS);
        Some(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap_x_2()
                        .text_xs()
                        .child(div().text_color(theme::text()).child(result.summary()))
                        .child(div().text_color(theme::muted()).child(result.run_details())),
                )
                .when(shown_rows > 0, |area| {
                    area.child(
                        div()
                            .relative()
                            .min_w_0()
                            .h(px(count_as_f32(shown_rows) * MATCH_ROW_HEIGHT))
                            .child(
                                uniform_list(
                                    "prompt-filter-matches",
                                    result.matches.len(),
                                    cx.processor(|detail, range: Range<usize>, _, cx| {
                                        range
                                            .filter_map(|position| {
                                                detail.render_prompt_filter_match(position, cx)
                                            })
                                            .collect()
                                    }),
                                )
                                .track_scroll(self.focus_drawer.match_scroll.clone())
                                .size_full(),
                            )
                            .child(VerticalScrollbar::new(
                                "prompt-filter-scrollbar",
                                ScrollbarTarget::Handle(
                                    self.focus_drawer
                                        .match_scroll
                                        .0
                                        .borrow()
                                        .base_handle
                                        .clone(),
                                ),
                            )),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .when(!result.matches.is_empty(), |actions| {
                            actions.child(
                                Button::new(
                                    "prompt-filter-apply",
                                    format!("Mark {markable} viewed"),
                                )
                                .primary()
                                .disabled(markable == 0)
                                .on_click(cx.listener(
                                    |detail, _, _, cx| {
                                        detail.apply_prompt_filter(cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            Button::new("prompt-filter-dismiss", "Dismiss")
                                .ghost()
                                .on_click(cx.listener(|detail, _, _, cx| {
                                    detail.dismiss_prompt_filter(cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// One match: its path, and the agent's reason under it as plain text
    /// (cut to one line, whole in the tooltip); faint once the file is
    /// viewed; a click shows the file in the diff.
    fn render_prompt_filter_match(
        &self,
        position: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let matched = self.prompt_filter.result.as_ref()?.matches.get(position)?;
        let is_viewed = self.file_review.is_viewed(&matched.filename);
        Some(
            div()
                .id(("prompt-filter-match", position))
                .h(px(MATCH_ROW_HEIGHT))
                .w_full()
                .min_w_0()
                .px_1()
                .flex()
                .flex_col()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .hover(|row| row.bg(theme::hover()))
                .when(is_viewed, |row| row.opacity(VIEWED_MATCH_OPACITY))
                .on_click(cx.listener(move |detail, _, _, cx| {
                    detail.show_prompt_filter_match(position, cx);
                }))
                .child(div().min_w_0().text_xs().child(FilePathLabel::new(
                    ("prompt-filter-path", position),
                    matched.filename.clone(),
                )))
                .child(
                    div()
                        .id(("prompt-filter-reason", position))
                        .min_w_0()
                        .text_xs()
                        .text_color(theme::muted())
                        .truncate()
                        .tooltip(TextTooltip::builder(matched.reason.clone()))
                        .child(matched.reason.clone()),
                )
                .into_any_element(),
        )
    }
}

/// A short failure line in the danger color.
fn render_error_line(text: impl Into<String>) -> impl IntoElement {
    div()
        .min_w_0()
        .text_xs()
        .text_color(theme::danger())
        .child(text.into())
}

/// What the run is doing, for the pulsing status.
fn progress_label(progress: Option<AgentProgress>) -> String {
    match progress {
        None => "Starting Claude…".into(),
        Some(AgentProgress::Filtering {
            matched,
            total_files,
        }) => format!("Filtering… {matched} of {total_files} files matched"),
        Some(AgentProgress::Exploring { tool_calls }) => {
            format!("Reading diffs… {}", counted(tool_calls, "read", "reads"))
        }
        Some(
            AgentProgress::Started
            | AgentProgress::Thinking
            | AgentProgress::Writing { .. }
            | AgentProgress::FetchingCode { .. }
            | AgentProgress::UnpackingCode
            | AgentProgress::ReviewingBrief { .. }
            | AgentProgress::ReviewingGuide { .. },
        ) => "Reading the changes…".into(),
    }
}
