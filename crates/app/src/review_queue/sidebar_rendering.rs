use gpui::{AnyElement, Context, FontWeight, SharedString, Window, div, list, prelude::*, px};
use qd_cache::QueueTab;
use qd_github::PullRequest;

use super::ReviewQueue;
use super::others_filter_rendering::{render_filter_button, render_others_empty_state};
use super::pin_button::{PinMark, render_pin_button};
use super::pull_request_row_rendering::{RowMarks, RowSource, render_pull_request_row};
use super::queue_row::QueueRow;
use super::refresh_status::RefreshStatus;
use super::repo_group::RepoGroup;
use super::row_progress_rendering::{RowProgress, render_viewed_progress_backdrop};
use super::stack_group::StackSource;
use super::stack_key::StackKey;
use super::stack_row_rendering::{
    LayerRenderContext, MixedLayerHighlight, on_layer_click, render_layer_row, render_stack_header,
};
use crate::controls::{
    FoldChevron, FoldState, NumberFlow, PulsingStatus, RepoMonogram, ResizeEdge, ResizeHandle,
    TextTooltip,
};
use crate::display_text::unix_now;
use crate::scrollbar::{ScrollbarTarget, VerticalScrollbar};
use crate::theme;

/// The hover group of a sidebar row: hovering the row shows its pin button.
pub(super) const QUEUE_ROW_GROUP: &str = "queue-row";
/// How narrow and how wide the sidebar can be dragged.
const MIN_SIDEBAR_WIDTH: f32 = 240.;
const MAX_SIDEBAR_WIDTH: f32 = 720.;
/// Shared corner radius for standalone PR cards and stack cards.
const CARD_RADIUS: f32 = 8.;
/// Horizontal insets for queue rows; the right edge reserves room for the
/// `10px` overlaid `VerticalScrollbar` so card borders never crowd the thumb.
const ROW_LEFT_INSET: f32 = 8.;
const ROW_RIGHT_INSET: f32 = 14.;

/// Position of a virtualized row inside a visually joined card group.
#[derive(Clone, Copy)]
struct CardSpan {
    is_first: bool,
    is_last: bool,
}

/// Which contiguous card group a virtualized row belongs to, if any.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StandaloneGroup {
    PullRequest,
    Opened,
    SearchTarget,
}

fn standalone_group(row: &QueueRow) -> Option<StandaloneGroup> {
    match row {
        QueueRow::PullRequest(_) => Some(StandaloneGroup::PullRequest),
        QueueRow::Opened(_) => Some(StandaloneGroup::Opened),
        QueueRow::TabTarget(_) | QueueRow::OpenTarget(_) => Some(StandaloneGroup::SearchTarget),
        _ => None,
    }
}

impl ReviewQueue {
    /// The left column: the tabs, search field and state, then the rows.
    pub(super) fn render_sidebar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(self.sidebar_width()))
            .h_full()
            .flex_shrink_0()
            .bg(theme::sidebar())
            .child(self.render_sidebar_header(window, cx))
            .when(self.shows_others_empty_state(), |sidebar| {
                sidebar.child(render_others_empty_state())
            })
            .when(!self.shows_others_empty_state(), |sidebar| {
                sidebar.child(
                    // The list fills the rest of the column, with a scrollbar over its right edge.
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(
                            list(
                                self.queue_list().clone(),
                                cx.processor(|queue, index, _window, cx| {
                                    queue.render_queue_row(index, cx)
                                }),
                            )
                            .size_full(),
                        )
                        .child(VerticalScrollbar::new(
                            "pull-requests-scrollbar",
                            ScrollbarTarget::List(self.queue_list().clone()),
                        )),
                )
            })
    }

    /// Whether the sidebar shows the Others tab's invitation to choose
    /// repositories instead of a list (no row to show either: no Opened
    /// group, no search).
    fn shows_others_empty_state(&self) -> bool {
        self.tab() == QueueTab::Others && !self.others_tab().has_watched() && self.rows().is_empty()
    }

    /// The divider right of the sidebar; dragging it resizes the sidebar.
    pub(super) fn render_sidebar_handle(&self, cx: &mut Context<Self>) -> ResizeHandle {
        let queue = cx.entity().downgrade();
        ResizeHandle::new(
            "sidebar-resize",
            ResizeEdge::Right,
            self.sidebar_width(),
            MIN_SIDEBAR_WIDTH,
            MAX_SIDEBAR_WIDTH,
            move |width, _, cx| {
                queue
                    .update(cx, |queue, cx| queue.set_sidebar_width(width, cx))
                    .ok();
            },
        )
    }

    /// The Mine / Review / Others / Pinned pills atop the list, the slim 28px
    /// search box, and transient status lines — 73px tall when idle, matching
    /// the right side panel header pixel-for-pixel.
    fn render_sidebar_header(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = self.render_status_line();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(10.))
            .py(px(8.))
            .border_b_1()
            .border_color(theme::border())
            .child(self.render_tabs(cx))
            .child(self.render_search_field(window, cx))
            .children(status)
    }

    /// Compact equal-width filter pills with tabular counts (`C2 Soft`).
    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_tab = self.tab();
        let tabs = [
            (
                QueueTab::Authored,
                "Mine",
                None,
                self.tab_count(QueueTab::Authored),
            ),
            (
                QueueTab::ReviewRequested,
                "Review",
                Some("To review"),
                self.tab_count(QueueTab::ReviewRequested),
            ),
            (
                QueueTab::Others,
                "Others",
                None,
                self.tab_count(QueueTab::Others),
            ),
            (
                QueueTab::Pinned,
                "Pinned",
                None,
                self.tab_count(QueueTab::Pinned),
            ),
        ];

        div()
            .id("queue-tabs")
            .flex()
            .items_center()
            .gap(px(4.))
            .children(tabs.into_iter().map(|(tab, label, tip, count)| {
                let is_active = active_tab == tab;
                div()
                    .id(SharedString::from(format!("queue-tab-{label}")))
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
                    .when_some(tip, |pill, tip| pill.tooltip(TextTooltip::builder(tip)))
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
                    .on_click(cx.listener(move |queue, _, _, cx| queue.show_tab(tab, cx)))
                    .child(div().truncate().child(label))
                    .child(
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
            }))
    }

    /// The refresh state, an opening pull request or stack layer, why one
    /// did not open, or why a pin was refused.
    fn render_status_line(&self) -> Option<AnyElement> {
        if let Some(notice) = self.pin_notice() {
            return Some(render_error_status(notice.clone()));
        }
        if let Some(target) = self.opening_target() {
            return Some(
                PulsingStatus::new(
                    "opening-pull-request",
                    format!("Opening {}…", target.label()),
                )
                .into_any_element(),
            );
        }
        if let Some(error) = self.open_error() {
            return Some(render_error_status(error.clone()));
        }
        if let Some(number) = self.opening_layer() {
            return Some(
                PulsingStatus::new("opening-layer", format!("Opening #{number} from GitHub…"))
                    .into_any_element(),
            );
        }
        if let Some(error) = self.layer_error() {
            return Some(render_error_status(error.clone()));
        }
        // Others' pull requests can fail alone (a watched repository gone or renamed).
        if self.tab() == QueueTab::Others
            && matches!(self.refresh_status(), RefreshStatus::Idle)
            && let Some(error) = self.others_tab().error()
        {
            return Some(render_error_status(format!("Others: {error}").into()));
        }
        match self.refresh_status() {
            RefreshStatus::Idle | RefreshStatus::Refreshing => None,
            RefreshStatus::Failed(message) => Some(render_error_status(message.clone())),
        }
    }

    /// Row `index` of the list; an empty element when it is gone.
    fn render_queue_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        self.render_known_queue_row(index, cx)
            .unwrap_or_else(|| div().into_any_element())
    }

    /// Computes whether `row` at `index` starts or ends a contiguous standalone card.
    fn standalone_card_span(&self, index: usize, row: &QueueRow) -> Option<CardSpan> {
        let group = standalone_group(row)?;
        let prev_same = index
            .checked_sub(1)
            .and_then(|i| self.rows().get(i))
            .and_then(standalone_group)
            == Some(group);
        let next_same = self
            .rows()
            .get(index + 1)
            .and_then(standalone_group)
            == Some(group);
        Some(CardSpan {
            is_first: !prev_same,
            is_last: !next_same,
        })
    }

    /// Row `index`, inset from the sidebar's edges; `None` when the row or
    /// what it shows is gone.
    fn render_known_queue_row(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.rows().get(index)?;
        let next_row = self.rows().get(index + 1);
        let element = self.render_queue_row_inner(index, row, cx)?;

        if let QueueRow::StackHeader(group) = row {
            let has_layers_below = !group.is_collapsed
                && matches!(next_row, Some(QueueRow::Layer { key, .. }) if *key == group.key);
            return Some(wrap_stack_header_card(element, has_layers_below));
        }
        if let QueueRow::Layer { key, .. } = row {
            let is_last = !matches!(
                next_row,
                Some(QueueRow::Layer { key: next_key, .. }) if next_key == key
            );
            return Some(wrap_stack_layer_card(element, is_last));
        }
        if let Some(span) = self.standalone_card_span(index, row) {
            return Some(wrap_standalone_card(element, span));
        }

        // Repo headers, Opened headers, Others filter card, empty notices.
        let starts_later_group =
            index > 0 && matches!(row, QueueRow::RepoHeader(_) | QueueRow::OpenedHeader { .. });
        Some(
            div()
                .w_full()
                .pl(px(ROW_LEFT_INSET))
                .pr(px(ROW_RIGHT_INSET))
                .when(
                    index == 0
                        && matches!(row, QueueRow::RepoHeader(_) | QueueRow::OpenedHeader { .. }),
                    |slot| slot.pt(px(4.)),
                )
                .when(starts_later_group, |slot| {
                    slot.pt(px(6.))
                        .child(div().w_full().h(px(1.)).bg(theme::border()).mb(px(8.)))
                })
                .pb(px(2.))
                .child(element)
                .into_any_element(),
        )
    }

    /// Dispatches a `QueueRow` to its inner row renderer before card framing.
    fn render_queue_row_inner(
        &self,
        index: usize,
        row: &QueueRow,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let selected_id = self.selected_pull_request().map(|selected| selected.id);
        let now = unix_now();
        let element = match row {
            QueueRow::RepoHeader(group) => render_repo_header(index, group, cx),
            QueueRow::OthersFilter(repo) => self.render_others_filter(repo, cx),
            QueueRow::NothingShown(repo) => self.render_nothing_shown(repo, cx),
            QueueRow::PullRequest(list_index) => {
                let pull_request = self.shown_list().get(*list_index)?;
                if self.tab() == QueueTab::Pinned
                    && self.lists().is_pin_placeholder(pull_request.id)
                {
                    let is_not_found = self.pinned_read.not_found.contains(&pull_request.id);
                    Self::render_pin_placeholder_row(pull_request, is_not_found, cx)
                } else {
                    render_pull_request_row(
                        self.tab(),
                        pull_request,
                        RowSource::Shown(*list_index),
                        self.row_marks(row, pull_request, selected_id),
                        now,
                        cx,
                    )
                }
            }
            QueueRow::Layer { key, entry, listed } => {
                self.render_layer_queue_row(key, *entry, *listed, selected_id, now, cx)?
            }
            QueueRow::StackHeader(group) => render_stack_header(index, group, self.tab(), cx),
            QueueRow::TabTarget(target_index) => {
                let target = self.tab_target(*target_index)?;
                Self::render_tab_target_row(*target_index, target, cx)
            }
            QueueRow::OpenTarget(target_index) => {
                let target = self.open_target(*target_index)?;
                Self::render_open_target_row(*target_index, target, cx)
            }
            QueueRow::OpenedHeader {
                pull_requests,
                is_collapsed,
            } => Self::render_opened_header(*pull_requests, *is_collapsed, cx),
            QueueRow::Opened(opened_index) => {
                let pull_request = self.lists().opened.get(*opened_index)?;
                render_pull_request_row(
                    self.tab(),
                    pull_request,
                    RowSource::Opened(pull_request.id),
                    self.row_marks(row, pull_request, selected_id),
                    now,
                    cx,
                )
            }
            QueueRow::NoMatches => self.render_no_matches(),
            QueueRow::PinnedHint => Self::render_pinned_hint(),
        };
        Some(element)
    }
}

/// Accent-bordered top slice of a joined virtualized Stack card.
fn wrap_stack_header_card(element: AnyElement, has_layers_below: bool) -> AnyElement {
    div()
        .w_full()
        .pl(px(ROW_LEFT_INSET))
        .pr(px(ROW_RIGHT_INSET))
        .pt(px(3.))
        .when(!has_layers_below, |slot| slot.pb(px(8.)))
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .rounded_t(px(CARD_RADIUS))
                .when(!has_layers_below, |card| {
                    card.rounded_b(px(CARD_RADIUS)).border_b_1()
                })
                .border_t_1()
                .border_l_1()
                .border_r_1()
                .border_color(theme::stack_border())
                .bg(theme::stack_header_bg())
                .child(element)
                .when(has_layers_below, |card| {
                    card.child(div().w_full().h(px(1.)).bg(theme::stack_header_border()))
                }),
        )
        .into_any_element()
}

/// Accent-bordered layer slice of a joined virtualized Stack card.
fn wrap_stack_layer_card(element: AnyElement, is_last: bool) -> AnyElement {
    div()
        .w_full()
        .pl(px(ROW_LEFT_INSET))
        .pr(px(ROW_RIGHT_INSET))
        .when(is_last, |slot| slot.pb(px(8.)))
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .border_l_1()
                .border_r_1()
                .when(is_last, |card| {
                    card.border_b_1().rounded_b(px(CARD_RADIUS))
                })
                .border_color(theme::stack_border())
                .bg(theme::panel())
                .child(element),
        )
        .into_any_element()
}

/// Neutral `panel` card slice for consecutive standalone PR, Opened, or search target rows.
fn wrap_standalone_card(element: AnyElement, span: CardSpan) -> AnyElement {
    div()
        .w_full()
        .pl(px(ROW_LEFT_INSET))
        .pr(px(ROW_RIGHT_INSET))
        .when(span.is_first, |slot| slot.pt(px(2.)))
        .when(span.is_last, |slot| slot.pb(px(6.)))
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .border_l_1()
                .border_r_1()
                .when(span.is_first, |card| {
                    card.border_t_1().rounded_t(px(CARD_RADIUS))
                })
                .when(span.is_last, |card| {
                    card.border_b_1().rounded_b(px(CARD_RADIUS))
                })
                .border_color(theme::border())
                .bg(theme::panel())
                .when(!span.is_first, |card| {
                    card.child(div().w_full().h(px(1.)).bg(theme::card_divider()))
                })
                .child(element),
        )
        .into_any_element()
}

impl ReviewQueue {
    /// Row of stack layer `entry` of the tree `key` (`listed`: its index in
    /// the shown list): its rail, title, marks and, when its pull request
    /// is known, its pin button; `None` when the tree or layer is gone.
    fn render_layer_queue_row(
        &self,
        key: &StackKey,
        entry: usize,
        listed: Option<usize>,
        selected_id: Option<u64>,
        now: i64,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tree = self.trees.group(key)?;
        let node = tree.entries.get(entry)?;
        let number = node.number;
        let pull_request = listed
            .and_then(|index| self.shown_list().get(index))
            .or_else(|| self.lists().find_by_number(&key.repo, number));
        let row = if let Some(pull_request) = pull_request {
            self.listed_layer_row(pull_request, selected_id, listed.is_some(), now)
        } else {
            let (native, index) = node.native.as_ref()?;
            self.other_layer_row(&key.repo, self.stack(native)?.layers.get(*index)?)
        };
        // A layer whose pull request is known can be pinned from its row.
        let row = match self.known_pull_request_by_number(&key.repo, number) {
            Some(known) => {
                let mark = PinMark::of(self.lists().find_pinned(known.id));
                row.with_pin(render_pin_button(known.id, mark, cx).into_any_element())
            }
            None => row,
        };
        let repo = key.repo.clone();
        let on_click = on_layer_click(
            repo.clone(),
            number,
            move |queue, cx| queue.open_tree_layer(&repo, number, cx),
            cx,
        );
        let on_path = self
            .selected_pull_request()
            .is_some_and(|selected| self.trees.on_path(key, entry, selected));
        let mixed = if tree.source() == StackSource::Mixed {
            let is_native = node.is_native_stack_member();
            let prev_is_native = entry
                .checked_sub(1)
                .and_then(|prev| tree.entries.get(prev))
                .is_some_and(super::queue_trees::TreeEntry::is_native_stack_member);
            if is_native {
                MixedLayerHighlight::NativeCore
            } else if prev_is_native {
                MixedLayerHighlight::FirstStackedOnTop {
                    extra_count: tree.extra_layer_count(),
                    native_stack: tree.primary_native_stack(),
                }
            } else {
                MixedLayerHighlight::None
            }
        } else {
            MixedLayerHighlight::None
        };
        let row_element = render_layer_row(
            row,
            LayerRenderContext {
                tab: self.tab(),
                rail: &node.rail,
                max_depth: tree.max_depth,
                on_path,
                mixed,
                parent_hint: tree.parent_hint(entry),
            },
            on_click,
        );
        Some(row_element)
    }

    /// What `row`, showing `pull_request`, marks: the selection, a stored
    /// brief, its pin, its repository before the number.
    fn row_marks(
        &self,
        row: &QueueRow,
        pull_request: &PullRequest,
        selected_id: Option<u64>,
    ) -> RowMarks {
        RowMarks {
            repository: self.repository_label_of(row, pull_request),
            is_selected: selected_id == Some(pull_request.id),
            has_brief: self.has_brief(&pull_request.repo, pull_request.number),
            pin: PinMark::of(self.lists().find_pinned(pull_request.id)),
            is_pin_not_found: self.pinned_read.not_found.contains(&pull_request.id),
            progress: self.row_progress(pull_request),
        }
    }
}

/// A failure in the header.
fn render_error_status(text: SharedString) -> AnyElement {
    div()
        .text_xs()
        .text_color(theme::danger())
        .child(text)
        .into_any_element()
}

/// A flat card-interior row frame: hover tint, selection wash with crisp 2px
/// left accent indicator, and hover group for revealing the row's pin button.
pub(super) fn card_row_frame(
    id: impl Into<gpui::ElementId>,
    is_selected: bool,
) -> gpui::Stateful<gpui::Div> {
    card_row_frame_with_surface(id, is_selected, None, theme::hover(), None)
}

/// Shared selectable row chrome inside a grouped card with a custom unselected
/// surface, hover color, and optional `[CHG-009]` background viewed progress fill
/// (calling `.hover(...)` at most once per `Div`).
pub(super) fn card_row_frame_with_surface(
    id: impl Into<gpui::ElementId>,
    is_selected: bool,
    rest_bg: Option<gpui::Rgba>,
    hover_bg: gpui::Rgba,
    progress: Option<RowProgress>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .overflow_hidden()
        .group(QUEUE_ROW_GROUP)
        .cursor_pointer()
        .when(is_selected, |row| row.bg(theme::selected()))
        .when(!is_selected, |row| {
            row.when_some(rest_bg, gpui::Styled::bg)
                .hover(move |style| style.bg(hover_bg))
        })
        .children(render_viewed_progress_backdrop(progress, is_selected))
        .when(is_selected, |row| {
            row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.))
                    .bg(theme::accent()),
            )
        })
}

/// A row's second line: small and quiet.
#[track_caller]
pub(super) fn render_meta(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .min_w_0()
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(theme::subtle())
        .truncate()
        .child(NumberFlow::label(text))
}

/// A repository's header: its monogram, name and owner, quiet tabular count,
/// optional Others filter button, and a chevron.
fn render_repo_header(
    row_index: usize,
    group: &RepoGroup,
    cx: &mut Context<ReviewQueue>,
) -> AnyElement {
    let repo = group.repo.clone();
    div()
        .id(SharedString::from(format!(
            "repo-header-{}",
            group.repo.full_name()
        )))
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(8.))
        .py(px(5.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::hover()))
        .on_click(cx.listener(move |queue, _, _, cx| queue.toggle_repository_group(&repo, cx)))
        .child(RepoMonogram::new(group.repo.name.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(group.repo.name.clone()),
                )
                .child(
                    div()
                        .relative()
                        .top(px(0.5))
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .line_height(px(16.))
                        .text_color(theme::subtle())
                        .child(group.repo.owner.clone()),
                ),
        )
        .child(
            div()
                .relative()
                .top(px(0.5))
                .flex_none()
                .px(px(4.))
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(theme::subtle())
                .child(NumberFlow::label(repo_count_text(group))),
        )
        .children(group.others.as_ref().map(|others| {
            render_filter_button(
                row_index,
                &group.repo,
                others.is_filter_active,
                others.is_filter_open,
                cx,
            )
        }))
        .child(FoldChevron::new(
            ("repo-fold", row_index),
            FoldState::of(group.is_collapsed),
        ))
        .into_any_element()
}

/// A repository header's count: in the Others tab, `4/12` while its
/// filter hides some; otherwise how many it shows.
fn repo_count_text(group: &RepoGroup) -> String {
    match &group.others {
        Some(others) if others.total != group.pull_requests => {
            format!("{}/{}", group.pull_requests, others.total)
        }
        Some(_) | None => group.pull_requests.to_string(),
    }
}
