use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use qd_cache::QueueTab;
use qd_github::{PullRequest, PullRequestBranches, PullRequestState};

use super::ReviewQueue;
use super::pin_button::{PinMark, render_pin_button};
use super::review_verdict_badge::ReviewVerdictBadge;
use super::row_repository_label::RowRepositoryLabel;
use super::sidebar_rendering::{render_meta, row_frame};
use crate::avatar_images::Avatar;
use crate::controls::{Pill, StartCroppedText, TextTooltip};
use crate::display_text::relative_age;
use crate::theme;

/// The open / draft ring before a pull request's title.
const STATE_RING_SIZE: f32 = 10.;
/// Text size of the mark on a pull request with a stored brief.
const BRIEF_MARK_SIZE: f32 = 11.;
/// The author's avatar in a pull request row's second line.
const ROW_AVATAR_SIZE: f32 = 14.;
/// Space above the state ring, so it sits level with the title's first line.
const STATE_RING_TOP: f32 = 4.;
/// The side of an opened row's remove button.
const REMOVE_BUTTON_SIZE: f32 = 18.;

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

    /// The ring before the title: green when open, grey for a draft, the
    /// merged tint when merged, the danger color when closed.
    fn ring_color(self) -> gpui::Rgba {
        match self {
            Self::Open => theme::success(),
            Self::Draft => theme::subtle(),
            Self::Closed => theme::danger(),
            Self::Merged => theme::merged(),
        }
    }

    /// A draft's title reads quieter.
    fn title_color(self) -> gpui::Rgba {
        match self {
            Self::Open | Self::Closed | Self::Merged => theme::text(),
            Self::Draft => theme::muted(),
        }
    }

    /// The pill in the metadata line: Draft, Closed or Merged; none when open.
    fn pill(self) -> Option<Pill> {
        match self {
            Self::Open => None,
            Self::Draft => Some(Pill::draft()),
            Self::Closed => Pill::pull_request_state(PullRequestState::Closed),
            Self::Merged => Pill::pull_request_state(PullRequestState::Merged),
        }
    }
}

/// One standalone, opened or pinned pull request: a state ring (open,
/// draft, closed or merged), its title on up to two lines, then `#number ·
/// author · age` (`name#number` or `owner/name#number` in a flat list, as
/// `RowMarks::repository` says), the viewer's review verdict, a Draft / Closed / Merged pill, and
/// a mark when it has a stored brief, then `base ← head` once its branches
/// are known; clicking selects it. It ends in its pin button (shown on
/// hover, always when pinned); an opened one also in a × that takes it out
/// of the Opened group.
pub(super) fn render_pull_request_row(
    tab: QueueTab,
    pull_request: &PullRequest,
    source: RowSource,
    marks: RowMarks,
    now: i64,
    cx: &mut Context<ReviewQueue>,
) -> AnyElement {
    let state = RowState::of(pull_request);
    let number = pull_request.number;
    row_frame(("pull-request", pull_request.id), marks.is_selected)
        .debug_selector(move || format!("queue-pull-request-{number}"))
        .flex()
        .gap_2p5()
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
        .child(
            div().flex_none().pt(px(STATE_RING_TOP)).child(
                div()
                    .size(px(STATE_RING_SIZE))
                    .rounded_full()
                    .border_2()
                    .border_color(state.ring_color()),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(state.title_color())
                        .line_clamp(2)
                        .child(pull_request.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(render_reference(pull_request, marks.repository))
                        .child(Avatar::new(
                            pull_request.author.avatar_url.clone(),
                            px(ROW_AVATAR_SIZE),
                        ))
                        .child(render_meta(format!(
                            "{} · {}",
                            pull_request.author.login,
                            relative_age(&pull_request.updated_at, now)
                        )))
                        .children(
                            pull_request
                                .viewer_review
                                .map(|review| ReviewVerdictBadge::new(Some(tab), review)),
                        )
                        .children(state.pill())
                        .when(marks.has_brief, |meta| meta.child(render_brief_mark()))
                        .when(marks.is_pin_not_found, |meta| {
                            meta.child(render_not_found_mark(pull_request.id, number))
                        }),
                )
                .children(pull_request.branches.as_ref().map(render_branches)),
        )
        .child(render_pin_button(pull_request.id, marks.pin, cx))
        .children(match source {
            RowSource::Shown(_) => None,
            RowSource::Opened(id) => Some(render_remove_button(id, cx)),
        })
        .into_any_element()
}

/// A row's reference before the author: `#12 ·`, or in a flat list
/// `widgets#12 ·` / `octo/widgets#12 ·`, in the metadata's muted style. The
/// number never shrinks; a repository too long for the row gives way from
/// its start (`…dgets#12`). Its debug selector names the pull request and
/// what the row reads (`queue-reference-12 widgets#12`).
fn render_reference(pull_request: &PullRequest, label: RowRepositoryLabel) -> impl IntoElement {
    let repository = label.text(&pull_request.repo);
    let number = pull_request.number;
    let reads = format!("{}#{number}", repository.as_deref().unwrap_or_default());
    let id = pull_request.id;
    div()
        .debug_selector(move || format!("queue-reference-{id} {reads}"))
        .min_w_0()
        .flex()
        .items_center()
        .when(repository.is_none(), Styled::flex_none)
        .children(repository.map(|repository| {
            div()
                .min_w_0()
                .text_xs()
                .text_color(theme::subtle())
                .child(StartCroppedText::new(repository))
        }))
        .child(
            div()
                .debug_selector(move || format!("queue-number-{id}"))
                .flex_none()
                .child(render_meta(format!("#{number} ·"))),
        )
}

/// The quiet mark on a pinned row GitHub answered 404 or 410 for this
/// session (the repository deleted, access lost): its pin keeps the last
/// copy and is not read again until a refresh by hand or a new pin, as
/// the tooltip says.
fn render_not_found_mark(id: u64, number: u64) -> impl IntoElement {
    div()
        .id(("pin-not-found", id))
        .debug_selector(move || format!("queue-pin-not-found-{number}"))
        .flex_none()
        .text_xs()
        .text_color(theme::subtle())
        .tooltip(TextTooltip::builder(
            "GitHub did not find it: read again after ⌘R or a new pin",
        ))
        .child("Not found")
}

/// The × of an opened row: takes it out of the Opened group, without
/// selecting the row.
fn render_remove_button(id: u64, cx: &mut Context<ReviewQueue>) -> impl IntoElement {
    div()
        .id(("opened-remove", id))
        .debug_selector(move || format!("opened-remove-{id}"))
        .flex_none()
        .size(px(REMOVE_BUTTON_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .text_sm()
        .text_color(theme::muted())
        .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
        .tooltip(TextTooltip::builder("Remove from Opened"))
        .on_click(cx.listener(move |queue, _, _, cx| {
            cx.stop_propagation();
            queue.remove_opened(id, cx);
        }))
        .child("×")
}

/// A pull request's branches as `base ← head`, in the code font: the
/// branch it goes into, then the one it comes from. Each name truncates on
/// its own, so a long head branch leaves the base readable.
fn render_branches(branches: &PullRequestBranches) -> impl IntoElement {
    let branch_name = |name: &str| {
        div()
            .min_w_0()
            .truncate()
            .child(SharedString::from(name.to_owned()))
    };
    div()
        .flex()
        .items_center()
        .gap_1()
        .min_w_0()
        .font_family(theme::MONO_FONT)
        .text_xs()
        .text_color(theme::subtle())
        .child(branch_name(&branches.base_ref))
        .child(div().flex_none().child("←"))
        .child(branch_name(&branches.head_ref))
}

/// The mark of a pull request with a stored brief: a small star in the
/// accent color.
pub(super) fn render_brief_mark() -> impl IntoElement {
    div()
        .flex_none()
        .text_size(px(BRIEF_MARK_SIZE))
        .text_color(theme::accent())
        .child("✦")
}
