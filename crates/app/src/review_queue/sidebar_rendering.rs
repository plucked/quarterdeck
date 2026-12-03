use gpui::{AnyElement, Context, FontWeight, SharedString, div, list, prelude::*, px};
use qd_cache::QueueTab;
use qd_github::PullRequest;

use super::ReviewQueue;
use super::others_filter_rendering::{render_filter_button, render_others_empty_state};
use super::pin_button::{PinMark, render_pin_button};
use super::pull_request_row_rendering::{RowMarks, RowSource, render_pull_request_row};
use super::queue_row::QueueRow;
use super::refresh_status::RefreshStatus;
use super::repo_group::RepoGroup;
use super::stack_key::StackKey;
use super::stack_row_rendering::{on_layer_click, render_layer_row, render_stack_header};
use crate::controls::{
    FoldChevron, FoldState, NumberFlow, Pill, PillStyle, PulsingStatus, RepoMonogram, ResizeEdge,
    ResizeHandle, SegmentedControl, view_option,
};
use crate::display_text::unix_now;
use crate::scrollbar::{ScrollbarTarget, VerticalScrollbar};
use crate::theme;

/// The hover group of a sidebar row: hovering the row shows its pin button.
pub(super) const QUEUE_ROW_GROUP: &str = "queue-row";
/// How narrow and how wide the sidebar can be dragged.
const MIN_SIDEBAR_WIDTH: f32 = 240.;
const MAX_SIDEBAR_WIDTH: f32 = 720.;

impl ReviewQueue {
    /// The left column: the tabs, refresh button and state, then the rows.
    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(self.sidebar_width()))
            .h_full()
            .flex_shrink_0()
            .bg(theme::sidebar())
            .child(self.render_sidebar_header(cx))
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

    /// The Mine / To review / Others / Pinned tabs atop the list, the search field,
    /// and what is going on (refreshing, opening a layer or a pull request,
    /// a failure) while it lasts.
    fn render_sidebar_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.render_status_line();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_3()
            .pb_2()
            .child(
                div()
                    .id("queue-tabs-scroll")
                    .flex()
                    .overflow_x_scroll()
                    // Auto margins center the tabs when they fit and leave the first tab
                    // reachable when large counts need more than the sidebar's width.
                    .child(div().flex_none().mx_auto().child(self.render_tabs(cx))),
            )
            .child(self.render_search_field())
            .children(status.map(|line| div().px_3().child(line)))
    }

    /// The Mine / To review / Others / Pinned tabs with their counts
    /// (Others: those its filters show; each tab's matches while a search
    /// is typed).
    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.tab();
        let authored = self.tab_count(QueueTab::Authored);
        let review_requested = self.tab_count(QueueTab::ReviewRequested);
        let others = self.tab_count(QueueTab::Others);
        let pinned = self.tab_count(QueueTab::Pinned);
        let queue = cx.entity().downgrade();
        let show_tab = |tab| view_option(&queue, tab, ReviewQueue::show_tab);
        SegmentedControl::new("queue-tabs")
            .quiet()
            .option(
                format!("Mine  {authored}"),
                tab == QueueTab::Authored,
                show_tab(QueueTab::Authored),
            )
            .option(
                format!("To review  {review_requested}"),
                tab == QueueTab::ReviewRequested,
                show_tab(QueueTab::ReviewRequested),
            )
            .option(
                format!("Others  {others}"),
                tab == QueueTab::Others,
                show_tab(QueueTab::Others),
            )
            .option(
                format!("Pinned  {pinned}"),
                tab == QueueTab::Pinned,
                show_tab(QueueTab::Pinned),
            )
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
            RefreshStatus::Idle => None,
            RefreshStatus::Refreshing => {
                Some(PulsingStatus::new("refreshing", "Refreshing from GitHub…").into_any_element())
            }
            RefreshStatus::Failed(message) => Some(render_error_status(message.clone())),
        }
    }

    /// Row `index` of the list; an empty element when it is gone.
    fn render_queue_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        self.render_known_queue_row(index, cx)
            .unwrap_or_else(|| div().into_any_element())
    }

    /// Row `index`, inset from the sidebar's edges; `None` when the row or
    /// what it shows is gone.
    fn render_known_queue_row(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected_id = self.selected_pull_request().map(|selected| selected.id);
        let now = unix_now();
        let row = self.rows().get(index)?;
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
                    return Some(Self::render_pin_placeholder_row(
                        pull_request,
                        is_not_found,
                        cx,
                    ));
                }
                render_pull_request_row(
                    self.tab(),
                    pull_request,
                    RowSource::Shown(*list_index),
                    self.row_marks(row, pull_request, selected_id),
                    now,
                    cx,
                )
            }
            QueueRow::Layer { key, entry, listed } => {
                self.render_layer_queue_row(key, *entry, *listed, selected_id, cx)?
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
        // Inset from the sidebar's edges; the row keeps the full width inside
        // (`w_full`: the list's width bounds it, so wrapping content such as
        // filter chips wraps instead of widening the row).
        // A repository (or the Opened group) after the first starts below a divider.
        let starts_later_group =
            index > 0 && matches!(row, QueueRow::RepoHeader(_) | QueueRow::OpenedHeader { .. });
        Some(
            div()
                .w_full()
                .px_2()
                .when(!matches!(row, QueueRow::Layer { .. }), |frame| {
                    frame.pb_0p5()
                })
                .when(starts_later_group, |row| {
                    row.pt_2()
                        .child(div().mx_2().mb_2().h(px(1.)).bg(theme::border()))
                })
                .child(element)
                .into_any_element(),
        )
    }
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
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tree = self.trees.group(key)?;
        let node = tree.entries.get(entry)?;
        let number = node.number;
        let pull_request = listed
            .and_then(|index| self.shown_list().get(index))
            .or_else(|| self.lists().find_by_number(&key.repo, number));
        let row = if let Some(pull_request) = pull_request {
            self.listed_layer_row(pull_request, selected_id, listed.is_some())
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
        let row_element = render_layer_row(
            self.tab(),
            row,
            &node.rail,
            tree.max_depth,
            on_path,
            tree.parent_hint(entry),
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

/// A row's frame (placed inset by the list): rounded corners, a hover tint
/// and the selection; its hover shows the row's pin button.
pub(super) fn row_frame(
    id: impl Into<gpui::ElementId>,
    is_selected: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(QUEUE_ROW_GROUP)
        .px_2()
        .py_2()
        .rounded_lg()
        .cursor_pointer()
        .when(is_selected, |row| row.bg(theme::selected()))
        .when(!is_selected, |row| {
            row.hover(|style| style.bg(theme::hover()))
        })
}

/// A row's second line: small and quiet.
#[track_caller]
pub(super) fn render_meta(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .min_w_0()
        .text_xs()
        .text_color(theme::subtle())
        .truncate()
        .child(NumberFlow::label(text))
}

/// A repository's header: its monogram, name and owner, a pill with how
/// many pull requests it has here, and a chevron. Clicking it folds or
/// unfolds the repository's group.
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
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded_lg()
        .cursor_pointer()
        .hover(|style| style.bg(theme::hover()))
        .on_click(cx.listener(move |queue, _, _, cx| queue.toggle_repository_group(&repo, cx)))
        .child(RepoMonogram::new(group.repo.name.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap_1p5()
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(group.repo.name.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(theme::subtle())
                        .child(group.repo.owner.clone()),
                ),
        )
        .child(Pill::new(repo_count_text(group), PillStyle::Filled))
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

/// A repository header's count: in the Others tab, `4 / 12` while its
/// filter hides some; otherwise how many it shows.
fn repo_count_text(group: &RepoGroup) -> String {
    match &group.others {
        Some(others) if others.total != group.pull_requests => {
            format!("{} / {}", group.pull_requests, others.total)
        }
        Some(_) | None => group.pull_requests.to_string(),
    }
}
