use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use qd_cache::QueueTab;
use qd_github::{PullRequest, PullRequestState};

use super::ReviewQueue;
use super::pin_button::{PinMark, render_pin_button};
use super::review_verdict_badge::ReviewVerdictBadge;
use super::row_progress_rendering::{RowProgress, render_metrics_subline};
use super::row_repository_label::RowRepositoryLabel;
use super::sidebar_rendering::{QUEUE_ROW_GROUP, card_row_frame_with_surface};
use crate::controls::{NumberFlow, Pill, StartCroppedText, TextTooltip};
use crate::display_text::relative_age;
use crate::theme;

/// Status dot diameter before a pull request's title.
const STATUS_DOT_SIZE: f32 = 7.;
/// Text size of the mark on a pull request with a stored brief.
const BRIEF_MARK_SIZE: f32 = 11.;
/// The side of an opened row's remove button.
const REMOVE_BUTTON_SIZE: f32 = 18.;
/// Indent for line 2 metadata so it aligns directly under the title text (`7px` dot + `6px` gap).
const SUB_ROW_INDENT: f32 = 13.;

/// Where a pull request row's pull request is, which decides what a click
/// does and whether it can be removed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RowSource {
    /// In the shown tab's list, at this index: a click selects it.
    Shown(usize),
    /// In the Opened group, by its id (the group can change between a
    /// frame and a click): a click selects it (and may re-read it), its ×
    /// takes it out of the group.
    Opened(u64),
}

/// What a pull request row marks besides its pull request.
#[derive(Clone, Copy)]
pub(super) struct RowMarks {
    /// What it shows of its repository before its number.
    pub repository: RowRepositoryLabel,
    pub is_selected: bool,
    /// It has a stored brief (a star says so).
    pub has_brief: bool,
    /// Whether it is pinned (its pin button's look).
    pub pin: PinMark,
    /// GitHub answered 404 or 410 when its pin was read this session: a
    /// quiet "Not found" says so, as its pin is not read again.
    pub is_pin_not_found: bool,
    /// Summary diff size and local viewed progress, when known.
    pub progress: Option<RowProgress>,
}

/// Where a pull request stands, as its sidebar row shows it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowState {
    Open,
    Draft,
    Closed,
    Merged,
}

impl RowState {
    fn of(pull_request: &PullRequest) -> Self {
        match (pull_request.state, pull_request.draft) {
            (PullRequestState::Merged, _) => Self::Merged,
            (PullRequestState::Closed, _) => Self::Closed,
            (PullRequestState::Open, true) => Self::Draft,
            (PullRequestState::Open, false) => Self::Open,
        }
    }

    fn title_color(self, is_selected: bool, is_viewed_complete: bool) -> gpui::Rgba {
        if is_selected {
            return theme::text();
        }
        if is_viewed_complete {
            return theme::queue_viewed_title();
        }
        match self {
            Self::Open | Self::Closed | Self::Merged => theme::text(),
            Self::Draft => theme::draft_title(),
        }
    }

    fn pill(self) -> Option<Pill> {
        match self {
            Self::Open => None,
            Self::Draft => Some(Pill::draft()),
            Self::Closed => Pill::pull_request_state(PullRequestState::Closed),
            Self::Merged => Pill::pull_request_state(PullRequestState::Merged),
        }
    }

    fn render_dot(self) -> impl IntoElement {
        let base = div().flex_none().size(px(STATUS_DOT_SIZE)).rounded_full();
        match self {
            Self::Open => base.bg(theme::open_dot()),
            Self::Draft => base.border(px(1.5)).border_color(theme::subtle()),
            Self::Closed => base.bg(theme::danger()),
            Self::Merged => base.bg(theme::merged()),
        }
    }
}

/// Shortens `"38m ago"` → `"38m"` for compact right-aligned triage age labels.
pub(super) fn short_relative_age(updated_at: &str, now: i64) -> String {
    let raw = relative_age(updated_at, now);
    raw.strip_suffix(" ago").unwrap_or(&raw).to_owned()
}

/// One standalone, opened or pinned pull request in the locked-in `C2 Soft`
/// + `[CHG-009]` L4 triage layout:
/// - Background: V3 Stronger Tint vertical viewed progress fill.
/// - Line 1: 7px status dot, `#number` (or `repo#number` in flat lists),
///   single-line title, compact badges, short age, in-flow pin button.
/// - Line 2 (indented 13px): optional `author` (omitted on Mine) and `head_branch`.
/// - Line 3 (indented 13px, when diff stats are known): `viewed/files` on the
///   left and `+add −del` on the right.
pub(super) fn render_pull_request_row(
    tab: QueueTab,
    pull_request: &PullRequest,
    source: RowSource,
    marks: RowMarks,
    now: i64,
    cx: &mut Context<ReviewQueue>,
) -> AnyElement {
    let number = pull_request.number;
    let tooltip = match (
        pull_request
            .branches
            .as_ref()
            .map(|b| format!("{} ← {}", b.base_ref, b.head_ref)),
        marks.progress.map(RowProgress::tooltip_summary),
    ) {
        (Some(branch), Some(stats)) => Some(format!("{branch}\n{stats}")),
        (Some(branch), None) => Some(branch),
        (None, Some(stats)) => Some(stats),
        (None, None) => None,
    };

    card_row_frame_with_surface(
        ("pull-request", pull_request.id),
        marks.is_selected,
        None,
        theme::hover(),
        marks.progress,
    )
    .debug_selector(move || format!("queue-pull-request-{number}"))
    .when_some(tooltip, |row, tip| row.tooltip(TextTooltip::builder(tip)))
    .px(px(10.))
    .py(px(7.))
    .flex()
    .flex_col()
    .gap(px(2.))
    .on_click(cx.listener(move |queue, _, _, cx| match source {
        RowSource::Shown(index) => queue.select(index, cx),
        RowSource::Opened(id) => {
            #[cfg(test)]
            {
                queue.opened_row_clicks += 1;
            }
            queue.select_opened(id, cx);
        }
    }))
    .child(render_title_line(tab, pull_request, source, marks, now, cx))
    .children(render_branch_meta_line(tab, pull_request, source, marks.is_selected))
    .children(
        marks
            .progress
            .map(|progress| render_metrics_subline(progress, marks.is_selected).pl(px(SUB_ROW_INDENT))),
    )
    .into_any_element()
}

/// Line 1 of a PR row: status dot, truncated title, badges, short age, pin/remove.
fn render_title_line(
    tab: QueueTab,
    pull_request: &PullRequest,
    source: RowSource,
    marks: RowMarks,
    now: i64,
    cx: &mut Context<ReviewQueue>,
) -> impl IntoElement {
    let state = RowState::of(pull_request);
    let is_selected = marks.is_selected;
    let age = short_relative_age(&pull_request.updated_at, now);
    let meta_color = if is_selected {
        theme::selected_meta()
    } else {
        theme::muted()
    };

    let is_opened = matches!(source, RowSource::Opened(_));
    let pinned_inline = marks.pin == PinMark::Pinned && !is_opened;
    let action_bg = if is_selected {
        theme::selected()
    } else {
        theme::hover()
    };

    let is_viewed_complete = marks.progress.is_some_and(RowProgress::is_complete);

    div()
        .h(px(20.))
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .child(state.render_dot())
        .child(render_reference(pull_request, marks.repository, is_selected))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(if is_selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(state.title_color(is_selected, is_viewed_complete))
                .truncate()
                .child(pull_request.title.clone()),
        )
        .children(state.pill())
        .when(marks.has_brief, |row| row.child(render_brief_mark()))
        .children(
            pull_request
                .viewer_review
                .map(|review| ReviewVerdictBadge::new(Some(tab), review)),
        )
        .when(marks.is_pin_not_found, |row| {
            row.child(render_not_found_mark(pull_request.id, pull_request.number))
        })
        .child(render_title_trailing(
            pull_request.id,
            source,
            marks,
            age,
            meta_color,
            pinned_inline,
            action_bg,
            cx,
        ))
}

#[allow(clippy::too_many_arguments)]
fn render_title_trailing(
    pull_request_id: u64,
    source: RowSource,
    marks: RowMarks,
    age: String,
    meta_color: gpui::Rgba,
    pinned_inline: bool,
    action_bg: gpui::Rgba,
    cx: &mut Context<ReviewQueue>,
) -> impl IntoElement {
    let age_label = div()
        .relative()
        .top(px(0.5))
        .flex_none()
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(meta_color);

    if pinned_inline {
        return div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(age_label.child(NumberFlow::label(age)))
            .child(render_pin_button(pull_request_id, marks.pin, cx));
    }

    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .child(
            age_label
                .group_hover(QUEUE_ROW_GROUP, |s| s.opacity(0.))
                .child(NumberFlow::label(age)),
        )
        .child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .pl(px(4.))
                .bg(action_bg)
                .flex()
                .items_center()
                .gap(px(2.))
                .opacity(0.)
                .group_hover(QUEUE_ROW_GROUP, |s| s.opacity(1.))
                .child(render_pin_button(pull_request_id, marks.pin, cx))
                .children(match source {
                    RowSource::Shown(_) => None,
                    RowSource::Opened(id) => Some(render_remove_button(id, cx)),
                }),
        )
}

/// Line 2 of a single PR row, indented under `#number`/title:
/// optional `author` (omitted on Mine) and `head_branch`.
fn render_branch_meta_line(
    tab: QueueTab,
    pull_request: &PullRequest,
    source: RowSource,
    is_selected: bool,
) -> Option<gpui::Div> {
    let show_author = tab != QueueTab::Authored || matches!(source, RowSource::Opened(_));
    let author = show_author.then_some(pull_request.author.login.as_str());
    let meta_color = if is_selected {
        theme::selected_meta()
    } else {
        theme::muted()
    };
    let branch_color = if is_selected {
        theme::selected_meta()
    } else {
        theme::branch_meta()
    };
    let head_ref = pull_request
        .branches
        .as_ref()
        .map(|branches| branches.head_ref.clone());
    if author.is_none() && head_ref.is_none() {
        return None;
    }

    Some(
        div()
            .pl(px(SUB_ROW_INDENT))
            .flex()
            .items_center()
            .gap(px(5.))
            .min_w_0()
            .line_height(px(14.))
            .children(author.map(|login| {
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .text_color(meta_color)
                    .child(login.to_owned())
            }))
            .children(head_ref.map(|head_ref| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .when(author.is_some(), |el| el.child(render_sep_dot(is_selected)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(branch_color)
                            .truncate()
                            .child(SharedString::from(head_ref)),
                    )
            })),
    )
}

fn render_sep_dot(is_selected: bool) -> impl IntoElement {
    div()
        .flex_none()
        .text_size(px(11.))
        .text_color(if is_selected {
            theme::selected_meta()
        } else {
            theme::subtle()
        })
        .opacity(0.6)
        .child("·")
}

/// A row's reference: `#14811`, or in a flat list `quarterdeck#14811` /
/// `plucked/quarterdeck#14811`. The `#number` never shrinks; a long repository
/// name crops from its start (`…rdeck#14811`).
fn render_reference(
    pull_request: &PullRequest,
    label: RowRepositoryLabel,
    is_selected: bool,
) -> impl IntoElement {
    let repository = label.text(&pull_request.repo);
    let number = pull_request.number;
    let reads = format!("{}#{number}", repository.as_deref().unwrap_or_default());
    let id = pull_request.id;
    let num_color = if is_selected {
        theme::selected_meta()
    } else {
        theme::muted()
    };

    div()
        .debug_selector(move || format!("queue-reference-{id} {reads}"))
        .min_w_0()
        .flex()
        .items_center()
        .font_family(theme::MONO_FONT)
        .text_size(px(11.))
        .text_color(num_color)
        .when(repository.is_none(), Styled::flex_none)
        .children(repository.map(|repository| {
            div()
                .min_w_0()
                .child(StartCroppedText::new(repository))
        }))
        .child(
            div()
                .debug_selector(move || format!("queue-number-{id}"))
                .flex_none()
                .child(NumberFlow::label(format!("#{number}"))),
        )
}

/// The quiet mark on a pinned row GitHub answered 404 or 410 for this session.
fn render_not_found_mark(id: u64, number: u64) -> impl IntoElement {
    div()
        .id(("pin-not-found", id))
        .debug_selector(move || format!("queue-pin-not-found-{number}"))
        .flex_none()
        .text_size(px(10.5))
        .text_color(theme::subtle())
        .tooltip(TextTooltip::builder(
            "GitHub did not find it: read again after ⌘R or a new pin",
        ))
        .child("Not found")
}

/// The × of an opened row: takes it out of the Opened group without selecting the row.
fn render_remove_button(id: u64, cx: &mut Context<ReviewQueue>) -> impl IntoElement {
    div()
        .id(("opened-remove", id))
        .debug_selector(move || format!("opened-remove-{id}"))
        .flex_none()
        .size(px(REMOVE_BUTTON_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(14.))
        .text_color(theme::muted())
        .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
        .tooltip(TextTooltip::builder("Remove from Opened"))
        .on_click(cx.listener(move |queue, _, _, cx| {
            cx.stop_propagation();
            queue.remove_opened(id, cx);
        }))
        .child("×")
}

/// The mark of a pull request with a stored brief: a small star in the accent color.
pub(super) fn render_brief_mark() -> impl IntoElement {
    div()
        .flex_none()
        .text_size(px(BRIEF_MARK_SIZE))
        .line_height(px(14.))
        .text_color(theme::accent())
        .child("✦")
}
