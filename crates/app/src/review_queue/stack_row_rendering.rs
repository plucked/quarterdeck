use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, SharedString, Window, div, prelude::*, px,
};
use qd_cache::QueueTab;
use qd_github::{PullRequest, RepoRef, StackLayer, ViewerReview};

use super::ReviewQueue;
use super::pull_request_row_rendering::{render_brief_mark, short_relative_age};
use super::queue_trees::LayerRail;
use super::review_verdict_badge::ReviewVerdictBadge;
use super::row_progress_rendering::{RowProgress, render_metrics_subline};
use super::sidebar_rendering::card_row_frame_with_surface;
use super::stack_group::{StackGroup, StackSource};
use crate::controls::{FoldChevron, FoldState, NumberFlow, Pill, PillStyle, TextTooltip};
use crate::count_as_f32::count_as_f32;
use crate::theme;

const SINGLE_LINE_ROW_HEIGHT: f32 = 34.;
const TWO_LINE_ROW_HEIGHT: f32 = 44.;
const TWO_LINE_NODE_CENTER_Y: f32 = 14.;
const MIXED_DIVIDER_HEIGHT: f32 = 20.;
const LANE_WIDTH: f32 = 14.;
const MAX_RAIL_INDENT: f32 = 68.;

/// `[CHG-006]` Visual role of a layer row inside a `StackSource::Mixed` tree.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MixedLayerHighlight {
    /// Non-mixed tree, or a subsequent branch-matched row after the split divider.
    None,
    /// Native GitHub-stack layer: receives the subtle core accent wash.
    NativeCore,
    /// First normal branch-matched PR transitioning from a native GitHub-stack PR:
    /// renders the `20px` `"STACKED ON TOP"` rail-bridged divider directly above it.
    FirstStackedOnTop {
        extra_count: usize,
        native_stack: Option<u64>,
    },
}

impl ReviewQueue {
    /// What the row of a stack layer in the shown list shows; context uses the
    /// same fields in a quieter color.
    pub(super) fn listed_layer_row(
        &self,
        pull_request: &PullRequest,
        selected_id: Option<u64>,
        is_listed: bool,
        now: i64,
    ) -> LayerRow {
        LayerRow {
            number: pull_request.number,
            id: ("stack-layer", pull_request.id).into(),
            title: pull_request.title.clone().into(),
            age: Some(short_relative_age(&pull_request.updated_at, now).into()),
            is_draft: pull_request.draft,
            is_listed,
            marks: LayerMarks {
                show_review_badge: match self.tab() {
                    // A prior verdict already gives this requested layer a "Review again" badge.
                    QueueTab::ReviewRequested => is_listed && pull_request.viewer_review.is_none(),
                    QueueTab::Authored | QueueTab::Others | QueueTab::Pinned => {
                        self.needs_review(&pull_request.repo, pull_request.number)
                    }
                },
                has_brief: self.has_brief(&pull_request.repo, pull_request.number),
                viewer_review: pull_request.viewer_review,
            },
            is_selected: selected_id == Some(pull_request.id),
            progress: self.row_progress(pull_request),
            pin: None,
        }
    }

    /// What the row of `stack_layer`, layer of a stack in `repo` that the shown
    /// list lacks, shows.
    pub(super) fn other_layer_row(&self, repo: &RepoRef, stack_layer: &StackLayer) -> LayerRow {
        let listed = self.lists().find_by_number(repo, stack_layer.number);
        LayerRow {
            number: stack_layer.number,
            id: SharedString::from(format!(
                "other-layer-{}-{}",
                repo.full_name(),
                stack_layer.number
            ))
            .into(),
            title: stack_layer.title.clone().into(),
            age: None,
            is_draft: stack_layer.is_draft,
            is_listed: false,
            marks: LayerMarks {
                show_review_badge: self.needs_review(repo, stack_layer.number),
                has_brief: self.has_brief(repo, stack_layer.number),
                viewer_review: listed.and_then(|pr| pr.viewer_review),
            },
            is_selected: self.is_selected(repo, stack_layer.number),
            progress: listed
                .and_then(|pr| self.row_progress(pr))
                .or_else(|| {
                    let stats = self
                        .loaded_diff_stats
                        .get(&stack_layer.pull_request_id)
                        .copied()?;
                    let viewed = self
                        .viewed_counts
                        .get(&stack_layer.pull_request_id)
                        .copied()
                        .unwrap_or(0);
                    Some(RowProgress::new(stats, viewed))
                }),
            pin: None,
        }
    }
}

/// The click on the row of layer `number` of a stack in `repo`: ⇧-click
/// starts the shown stack's combined review there; a plain click, or a
/// ⇧-click on a stack not shown, runs `open`.
pub(super) fn on_layer_click(
    repo: RepoRef,
    number: u64,
    open: impl Fn(&mut ReviewQueue, &mut Context<ReviewQueue>) + 'static,
    cx: &mut Context<ReviewQueue>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |queue, event: &ClickEvent, _, cx| {
        if !(event.modifiers().shift && queue.start_combined_at(&repo, number, cx)) {
            open(queue, cx);
        }
    })
}

/// Compact single-line header of a `C2 Soft` accent-tinted stack card:
/// stack glyph, `Stack #N` / `Stack from #N`, `→ base_ref`, layer count, and chevron.
pub(super) fn render_stack_header(
    row_index: usize,
    group: &StackGroup,
    tab: QueueTab,
    cx: &mut Context<ReviewQueue>,
) -> AnyElement {
    let fold_key = group.key.clone();
    let toggle_key = group.key.clone();
    let count_badge = match tab {
        QueueTab::ReviewRequested => format!("{}/{} to review", group.listed, group.size),
        QueueTab::Authored | QueueTab::Others | QueueTab::Pinned => {
            if group.source == StackSource::Mixed && group.native_count > 0 && group.extra_count > 0
            {
                format!("{} in GH · +{}", group.native_count, group.extra_count)
            } else {
                format!("{} layers", group.size)
            }
        }
    };
    let title = match group.source {
        StackSource::GitHub => format!("Stack #{}", group.key.number),
        StackSource::Mixed => group.native_stack.map_or_else(
            || format!("Stack from #{}", group.root),
            |number| format!("Stack #{number}"),
        ),
        StackSource::BranchMatches => format!("Stack from #{}", group.root),
    };
    let row_id = SharedString::from(format!(
        "stack-header-{}-{}-{}",
        group.key.branch_root,
        group.key.repo.full_name(),
        group.key.number
    ));
    let source_tip = format!("{} · {} layers", group.source.label(), group.size);

    div()
        .id(row_id)
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(8.))
        .py(px(5.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::hover()))
        .tooltip(TextTooltip::builder(source_tip))
        .on_click(cx.listener(move |queue, _, _, cx| queue.toggle_stack_group(&fold_key, cx)))
        .child(render_stack_glyph(group.branching))
        .child(
            div()
                .flex_none()
                .text_size(px(12.5))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(NumberFlow::label(title)),
        )
        .child(
            div()
                .relative()
                .top(px(0.5))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(theme::muted())
                .child(format!("→ {}", group.base_ref)),
        )
        .child(
            div()
                .relative()
                .top(px(0.5))
                .flex_none()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(theme::muted())
                .child(NumberFlow::label(count_badge)),
        )
        .child(
            FoldChevron::new(("stack-fold", row_index), FoldState::of(group.is_collapsed))
                .on_click(
                    cx.listener(move |queue, _, _, cx| queue.toggle_stack_group(&toggle_key, cx)),
                ),
        )
        .into_any_element()
}

/// The same line and nodes as the rows below, in miniature.
fn render_stack_glyph(branching: bool) -> impl IntoElement {
    let color = theme::accent();
    let node = |x, y| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .size(px(5.))
            .rounded_full()
            .bg(color)
    };
    let left = if branching { 3. } else { 7. };
    div()
        .relative()
        .flex_none()
        .w(px(18.))
        .h(px(20.))
        .child(
            div()
                .absolute()
                .left(px(left + 2.))
                .top(px(3.5))
                .w(px(1.))
                .h(px(13.))
                .bg(color),
        )
        .child(node(left, 1.))
        .child(node(left, 14.))
        .when(branching, |icon| {
            icon.child(
                div()
                    .absolute()
                    .left(px(left + 2.))
                    .top(px(9.5))
                    .w(px(10.))
                    .h(px(1.))
                    .bg(color),
            )
            .child(node(left + 9., 7.5))
        })
}

/// Continuous 1px stack tree rail spanning the full 34px layer height with zero
/// vertical gaps between neighboring virtual rows.
fn render_rail(
    rail: &LayerRail,
    max_depth: usize,
    selected: bool,
    on_path: bool,
    hollow_bg: gpui::Rgba,
    row_height: f32,
    node_y: f32,
) -> impl IntoElement {
    let depth = rail.lanes.len();
    let pitch = LANE_WIDTH.min(MAX_RAIL_INDENT / count_as_f32(max_depth.max(1)));
    let x = |lane| 6. + count_as_f32(lane) * pitch;
    let wire_color = theme::border();
    let active_wire = if on_path {
        theme::accent()
    } else {
        wire_color
    };
    let vertical = |lane, top, height, color| {
        div()
            .absolute()
            .left(px(x(lane)))
            .top(px(top))
            .w(px(1.))
            .h(px(height))
            .bg(color)
    };
    let mut gutter = div()
        .relative()
        .flex_none()
        .w(px(x(depth) + 8.))
        .h(px(row_height));
    for (lane, continues) in rail.lanes.iter().enumerate() {
        if lane + 1 == depth {
            let height = if *continues { row_height } else { node_y };
            gutter = gutter
                .child(vertical(lane, 0., height, active_wire))
                .child(
                    div()
                        .absolute()
                        .left(px(x(lane)))
                        .top(px(node_y - 0.5))
                        .w(px(pitch))
                        .h(px(1.))
                        .bg(active_wire),
                );
        } else if *continues {
            gutter = gutter.child(vertical(lane, 0., row_height, wire_color));
        }
    }
    let node_size = if selected { 8. } else { 7. };
    let node_radius = node_size / 2.;
    gutter
        .when(rail.straight_in, |g| {
            g.child(vertical(depth, 0., node_y, active_wire))
        })
        .when(rail.straight_out, |g| {
            g.child(vertical(depth, node_y, row_height - node_y, active_wire))
        })
        .child(
            div()
                .absolute()
                .left(px(x(depth) - node_radius + 0.5))
                .top(px(node_y - node_radius))
                .size(px(node_size))
                .rounded_full()
                .border(px(1.5))
                .border_color(if selected || on_path {
                    theme::accent()
                } else {
                    theme::subtle()
                })
                .bg(if selected {
                    theme::accent()
                } else {
                    hollow_bg
                }),
        )
}

/// `[CHG-006]` `20px` inline section divider separating native GitHub stack PRs
/// from branch-matched PRs stacked on top, bridging every continuing rail lane.
fn render_mixed_split_divider(
    pr_number: u64,
    rail: &LayerRail,
    max_depth: usize,
    on_path: bool,
    extra_count: usize,
    native_stack: Option<u64>,
) -> impl IntoElement {
    let depth = rail.lanes.len();
    let pitch = LANE_WIDTH.min(MAX_RAIL_INDENT / count_as_f32(max_depth.max(1)));
    let x = |lane| 6. + count_as_f32(lane) * pitch;
    let active_wire = if on_path {
        theme::accent()
    } else {
        theme::border()
    };

    let mut divider = div()
        .id(("mixed-stack-divider", pr_number))
        .debug_selector(|| "queue-mixed-stack-divider".into())
        .relative()
        .w_full()
        .h(px(MIXED_DIVIDER_HEIGHT))
        .flex()
        .items_center()
        .bg(theme::card_header_bg())
        .border_t_1()
        .border_color(theme::stack_header_border())
        .tooltip(TextTooltip::builder(native_stack.map_or_else(
            || "Normal PRs branched on top of the GitHub stack".to_owned(),
            |number| format!("Normal PRs branched on top of GitHub stack #{number}"),
        )));

    for (lane, continues) in rail.lanes.iter().enumerate() {
        let color = if lane + 1 == depth {
            Some(active_wire)
        } else if *continues {
            Some(theme::border())
        } else {
            None
        };
        if let Some(color) = color {
            divider = divider.child(
                div()
                    .absolute()
                    .left(px(4. + x(lane)))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(color),
            );
        }
    }
    if rail.straight_in {
        divider = divider.child(
            div()
                .absolute()
                .left(px(4. + x(depth)))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(active_wire),
        );
    }

    let label_left = x(depth.saturating_sub(1)) + 14.;
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            divider.child(
                div()
                    .ml(px(label_left))
                    .text_size(px(9.5))
                    .line_height(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::subtle())
                    .child(format!("STACKED ON TOP · {extra_count}")),
            ),
        )
        .child(div().w_full().h(px(1.)).bg(theme::card_divider()))
}

/// What one single-line layer row under a stack's header shows.
pub(super) struct LayerRow {
    id: gpui::ElementId,
    number: u64,
    title: SharedString,
    age: Option<SharedString>,
    is_draft: bool,
    /// Whether the shown list has it; other layers show muted.
    is_listed: bool,
    marks: LayerMarks,
    is_selected: bool,
    /// Summary diff size and local viewed progress, when known.
    progress: Option<RowProgress>,
    /// Its pin button, when its pull request is known.
    pin: Option<AnyElement>,
}

impl LayerRow {
    /// The row with `pin`, its pin button, at its end.
    pub(super) fn with_pin(mut self, pin: AnyElement) -> Self {
        self.pin = Some(pin);
        self
    }
}

/// What a layer row marks beside its title.
struct LayerMarks {
    /// Show the Review badge beside the title.
    show_review_badge: bool,
    /// It has a stored brief (a star says so).
    has_brief: bool,
    /// The viewer's latest review (a badge says which), when known.
    viewer_review: Option<ViewerReview>,
}

/// Layout context for rendering one stack layer row inside its tree.
pub(super) struct LayerRenderContext<'a> {
    pub tab: QueueTab,
    pub rail: &'a LayerRail,
    pub max_depth: usize,
    pub on_path: bool,
    pub mixed: MixedLayerHighlight,
    pub parent_hint: Option<String>,
}

/// Single-line 34px stack layer row inside the stack card, optionally preceded
/// by the `20px` `"STACKED ON TOP"` divider inside a mixed GitHub stack.
pub(super) fn render_layer_row(
    row: LayerRow,
    ctx: LayerRenderContext<'_>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let row_number = row.number;
    let is_native_core = ctx.mixed == MixedLayerHighlight::NativeCore;
    let layer_row = render_layer_row_body(
        row,
        ctx.tab,
        ctx.rail,
        ctx.max_depth,
        ctx.on_path,
        is_native_core,
        ctx.parent_hint,
        on_click,
    );

    match ctx.mixed {
        MixedLayerHighlight::FirstStackedOnTop {
            extra_count,
            native_stack,
        } => div()
            .w_full()
            .flex()
            .flex_col()
            .child(render_mixed_split_divider(
                row_number,
                ctx.rail,
                ctx.max_depth,
                ctx.on_path,
                extra_count,
                native_stack,
            ))
            .child(layer_row)
            .into_any_element(),
        MixedLayerHighlight::None | MixedLayerHighlight::NativeCore => layer_row.into_any_element(),
    }
}

/// The stack layer row itself: tree rail + 2-line L4 layout (`#number` + title
/// on line 1, `viewed/files` + `+add −del` on line 2) when diff stats are known,
/// or a compact 34px single-line row while diff stats have not yet loaded.
#[allow(clippy::too_many_arguments)]
fn render_layer_row_body(
    row: LayerRow,
    tab: QueueTab,
    rail: &LayerRail,
    max_depth: usize,
    on_path: bool,
    is_native_core: bool,
    parent_hint: Option<String>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let row_id = row.id.clone();
    let is_selected = row.is_selected;
    let progress = row.progress;
    let is_two_line = progress.is_some();
    let row_height = if is_two_line {
        TWO_LINE_ROW_HEIGHT
    } else {
        SINGLE_LINE_ROW_HEIGHT
    };
    let node_y = if is_two_line {
        TWO_LINE_NODE_CENTER_Y
    } else {
        row_height / 2.
    };
    let is_viewed_complete = progress.is_some_and(RowProgress::is_complete);
    let meta_color = if is_selected {
        theme::selected_meta()
    } else {
        theme::muted()
    };
    let title_color = if is_selected {
        theme::text()
    } else if !row.is_listed {
        theme::muted()
    } else if is_viewed_complete {
        theme::queue_viewed_title()
    } else if row.is_draft {
        theme::draft_title()
    } else {
        theme::text()
    };
    let hollow_bg = if is_native_core {
        theme::stack_native_bg()
    } else {
        theme::panel()
    };

    let (rest_bg, hover_bg) = if is_native_core {
        (Some(theme::stack_native_bg()), theme::stack_native_hover())
    } else {
        (None, theme::hover())
    };

    let tooltip = match (parent_hint, progress.map(RowProgress::tooltip_summary)) {
        (Some(hint), Some(stats)) => Some(format!("{hint}\n{stats}")),
        (Some(hint), None) => Some(hint),
        (None, Some(stats)) => Some(stats),
        (None, None) => None,
    };

    let top_line = render_layer_top_line(row, tab, meta_color, title_color);

    card_row_frame_with_surface(row_id, is_selected, rest_bg, hover_bg, progress)
        .when_some(tooltip, |frame, tip| {
            frame.tooltip(TextTooltip::builder(tip))
        })
        .pl(px(4.))
        .pr(px(8.))
        .h(px(row_height))
        .flex()
        .items_center()
        .gap(px(6.))
        .on_click(on_click)
        .child(render_rail(
            rail, max_depth, is_selected, on_path, hollow_bg, row_height, node_y,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(2.))
                .child(top_line)
                .children(progress.map(|p| render_metrics_subline(p, is_selected))),
        )
}

/// Line 1 of a stack layer row: `#number`, title, badges, age, and pin.
fn render_layer_top_line(
    row: LayerRow,
    tab: QueueTab,
    meta_color: gpui::Rgba,
    title_color: gpui::Rgba,
) -> gpui::Div {
    let row_number = row.number;
    let is_selected = row.is_selected;
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .min_w_0()
        .child(
            div()
                .relative()
                .top(px(0.5))
                .flex_none()
                .font_family(theme::MONO_FONT)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(meta_color)
                .child(format!("#{row_number}")),
        )
        .child(
            div()
                .debug_selector(move || format!("queue-layer-title-{row_number}"))
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .line_height(px(16.))
                .font_weight(if is_selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(title_color)
                .truncate()
                .child(row.title),
        )
        .when(row.is_draft, |line| line.child(Pill::draft()))
        .when(row.marks.show_review_badge, |line| {
            line.child(Pill::new("Review", PillStyle::Accent).compact())
        })
        .when(row.marks.has_brief, |line| line.child(render_brief_mark()))
        .children(
            row.marks
                .viewer_review
                .map(|review| ReviewVerdictBadge::new(row.is_listed.then_some(tab), review)),
        )
        .children(row.age.map(|age| {
            div()
                .relative()
                .top(px(0.5))
                .flex_none()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(meta_color)
                .child(NumberFlow::label(age))
        }))
        .children(row.pin)
}
