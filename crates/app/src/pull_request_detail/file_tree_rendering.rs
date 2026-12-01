use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, ImageSource, IntoElement, Resource, Rgba, Stateful, Styled, div, img,
    prelude::*, px, uniform_list,
};
use qd_file_tree::{FileIcon, TreeNodeKind, TreeRow};

use super::folder_viewed_state::FolderViewedState;
use super::line_counts::LineCounts;
use super::pull_request_detail::PullRequestDetail;
use crate::app_settings::AppSettings;
use crate::bundled_assets::file_icon_path;
use crate::controls::{
    CheckState, Checkbox, FOLD_CHEVRON_SIZE, FoldChevron, FoldState, NumberFlow, Pill, PillStyle,
    TextTooltip,
};
use crate::diff_view::{FILE_STATUS_BADGE_SIZE, render_file_status_badge};
use crate::display_text::counted;
use crate::scrollbar::{ScrollbarTarget, VerticalScrollbar};
use crate::theme;

/// Height of one tree row; the tree is a uniform list.
const TREE_ROW_HEIGHT: f32 = 24.;
/// Indent per tree level.
const TREE_INDENT: f32 = 12.;
/// Compact drawers reserve their width for names and viewed controls.
const TREE_DETAILS_WIDTH: f32 = 360.;
/// Size of the line counts' monospace font, and the width of one of its characters.
const COUNT_FONT_SIZE: f32 = 10.;
const COUNT_CHARACTER_WIDTH: f32 = 6.1;
/// Edge length of a file's type icon, centered where a folder's chevron sits.
const FILE_ICON_SIZE: f32 = 16.;
/// How visible a viewed file's icon is, so it fades with the name.
const VIEWED_ICON_OPACITY: f32 = 0.5;
/// Edge length of the dot on a file's viewed box when the file changed
/// since it was marked viewed, and how far it reaches past the box's corner.
const CHANGED_DOT_SIZE: f32 = 7.;
const CHANGED_DOT_OVERHANG: f32 = 2.;
/// What the dot's tooltip says.
const CHANGED_SINCE_VIEWED_HINT: &str = "Changed since you marked it viewed";

/// Widths of the added and removed columns, wide enough for the largest
/// count a row shows.
#[derive(Clone, Copy)]
struct CountColumns {
    additions_width: f32,
    deletions_width: f32,
}

/// What every tree row of one frame shares: the count columns' widths and
/// the file at the top of the diff (highlighted), found once per frame.
#[derive(Clone, Copy)]
struct TreeFrame {
    columns: CountColumns,
    current_file: Option<usize>,
}

impl CountColumns {
    /// Columns that fit `largest` with its sign.
    fn fitting(largest: LineCounts) -> Self {
        Self {
            additions_width: count_width(largest.additions),
            deletions_width: count_width(largest.deletions),
        }
    }
}

impl PullRequestDetail {
    /// The tree rows as a uniform list with its scrollbar, or a note when
    /// the filters hide everything.
    pub(super) fn render_tree_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.file_tree().rows().is_empty() {
            return div()
                .p_3()
                .text_xs()
                .text_color(theme::muted())
                .child("No file matches the filters.")
                .into_any_element();
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                uniform_list(
                    "file-tree",
                    self.file_tree().rows().len(),
                    cx.processor(|detail, range, _window, cx| detail.render_tree_rows(range, cx)),
                )
                .track_scroll(self.file_tree().scroll().clone())
                .size_full(),
            )
            .child(VerticalScrollbar::new(
                "file-tree-scrollbar",
                ScrollbarTarget::Handle(self.file_tree().scroll().0.borrow().base_handle.clone()),
            ))
            .into_any_element()
    }

    /// The visible tree rows in `range`, their count columns sized for the
    /// largest counts any row shows so every row's numbers line up.
    fn render_tree_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let frame = TreeFrame {
            columns: CountColumns::fitting(self.file_tree().widest_line_counts()),
            current_file: self.current_file(),
        };
        range
            .filter_map(|index| {
                let row = *self.file_tree().rows().get(index)?;
                Some(self.render_tree_row(index, row, frame, cx))
            })
            .collect()
    }

    /// A folder row (chevron, name) or a file row (name), indented by
    /// depth, then right-aligned columns: added and removed lines, the
    /// file's status badge, the viewed box. The file at the top of the diff
    /// is highlighted.
    fn render_tree_row(
        &self,
        index: usize,
        row: TreeRow,
        frame: TreeFrame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = div()
            .id(gpui::SharedString::from(format!(
                "tree-node-{}",
                self.file_tree().tree().node(row.node).path
            )))
            .flex()
            .items_center()
            .gap_1p5()
            .w_full()
            .h(px(TREE_ROW_HEIGHT))
            .pl(px(TREE_INDENT
                * f32::from(u16::try_from(row.depth).unwrap_or(u16::MAX))
                + 10.))
            .pr_3()
            .text_sm()
            .cursor_pointer();
        // Each row sets its own hover style: gpui allows one per element.
        match &self.file_tree().tree().node(row.node).kind {
            TreeNodeKind::Folder { .. } => {
                self.render_folder_row(base, index, row, frame.columns, cx)
            }
            TreeNodeKind::File { file } => self.render_file_row(base, index, *file, row, frame, cx),
        }
    }

    /// A folder: chevron, name, changed-file count, changed lines, and its
    /// tri-state viewed box. Optional heat colors the name and count only.
    fn render_folder_row(
        &self,
        base: Stateful<Div>,
        index: usize,
        row: TreeRow,
        columns: CountColumns,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tree = self.file_tree().tree();
        let node = tree.node(row.node);
        let path = node.path.clone();
        let is_collapsed = self.file_tree().is_folder_collapsed(&path);
        // Worked out once per row refresh, not per frame: a top folder covers every file.
        let summary = self.file_tree().folder_summary(row.node);
        let state = summary.map_or(FolderViewedState::None, |summary| summary.viewed);
        let counts = summary.map(|summary| summary.lines).unwrap_or_default();
        let file_count = summary.map_or(0, |summary| summary.file_count);
        let heat = summary.map_or(0., |summary| summary.heat);
        let heat_color = AppSettings::folder_heatmap(cx).then(|| theme::folder_heat(heat));
        let name_color = heat_color.unwrap_or_else(theme::muted);
        let folder = row.node;
        base.tooltip(TextTooltip::builder(node.path.clone()))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |detail, _, _, cx| detail.toggle_folder(&path, cx)))
            .child(FoldChevron::new(
                ("folder-fold", index),
                FoldState::of(is_collapsed),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(name_color)
                    .child(node.name.clone()),
            )
            .when(self.side_panel_width() >= 300., |row| {
                row.child(
                    div()
                        .id(("folder-count", index))
                        .flex_none()
                        .tooltip(TextTooltip::builder(format!(
                            "{} in this folder and its subfolders matching the current filters",
                            counted(file_count, "changed file", "changed files")
                        )))
                        .child(
                            Pill::new(counted(file_count, "file", "files"), PillStyle::Filled)
                                .compact()
                                .text_color(name_color),
                        ),
                )
            })
            .when(self.side_panel_width() >= TREE_DETAILS_WIDTH, |row| {
                row.child(render_line_counts(counts, columns))
            })
            .when(self.side_panel_width() >= TREE_DETAILS_WIDTH, |row| {
                row.child(div().flex_none().w(px(FILE_STATUS_BADGE_SIZE)))
            })
            .child(
                div()
                    .id(("folder-viewed", index))
                    .tooltip(TextTooltip::builder(match state {
                        FolderViewedState::All => "Mark matching files in this folder as unviewed",
                        _ => "Mark matching files in this folder as viewed",
                    }))
                    .flex_none()
                    .on_click(cx.listener(move |detail, _, _, cx| {
                        cx.stop_propagation();
                        detail.toggle_folder_viewed(folder, cx);
                    }))
                    .child(Checkbox::new(folder_check_state(state))),
            )
            .into_any_element()
    }

    /// A file: its type icon (in the chevron's column, so file and folder
    /// names line up), name, its added and removed lines, a badge when it
    /// was added, removed or moved, and its viewed box, with an accent dot
    /// on its corner when the file changed since it was marked viewed.
    fn render_file_row(
        &self,
        base: Stateful<Div>,
        index: usize,
        file: usize,
        row: TreeRow,
        frame: TreeFrame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(loaded) = self.loaded_files().get(file) else {
            return base.into_any_element();
        };
        let is_current = frame.current_file == Some(file);
        let columns = frame.columns;
        let name = self.file_tree().tree().node(row.node).name.clone();
        let is_viewed = self.file_review().is_viewed(loaded.filename());
        let is_changed_since_viewed = self
            .file_review()
            .is_changed_since_viewed(loaded.filename());
        let counts = LineCounts {
            additions: loaded.file.additions,
            deletions: loaded.file.deletions,
        };
        // A plain modification needs no badge; the counts say enough.
        let badge = match loaded.file.status.as_str() {
            "modified" | "changed" => None,
            status => Some(render_file_status_badge(status)),
        };
        // The current file keeps its highlight under the pointer, so a click
        // shows where it landed.
        let hover_background = if is_current {
            theme::selected()
        } else {
            theme::hover()
        };
        base.tooltip(TextTooltip::builder(format!(
            "{} · +{} −{}",
            loaded.filename(),
            counts.additions,
            counts.deletions
        )))
        .when(is_current, |row| row.bg(theme::selected()))
        .hover(move |style| style.bg(hover_background))
        .on_click(cx.listener(move |detail, _, _, cx| detail.show_file_in_diff(file, cx)))
        .child(render_file_icon(loaded.facets.icon, is_viewed))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(is_viewed, |name| name.text_color(theme::subtle()))
                .child(name),
        )
        .when(self.side_panel_width() >= TREE_DETAILS_WIDTH, |row| {
            row.child(render_line_counts(counts, columns))
        })
        .child(
            div()
                .flex_none()
                .w(px(FILE_STATUS_BADGE_SIZE))
                .children(badge),
        )
        .child(
            div()
                .id(("file-viewed", index))
                .relative()
                .flex_none()
                .on_click(cx.listener(move |detail, _, _, cx| {
                    cx.stop_propagation();
                    detail.toggle_file_viewed(file, cx);
                }))
                .child(Checkbox::new(CheckState::from_bool(is_viewed)))
                // On the box's corner, so the row's columns stay where they are.
                .when(is_changed_since_viewed, |viewed| {
                    viewed
                        .tooltip(TextTooltip::builder(CHANGED_SINCE_VIEWED_HINT))
                        .child(render_changed_dot())
                }),
        )
        .into_any_element()
    }
}

/// A file's type icon, centered in a column as wide as a fold chevron;
/// faded once the file is viewed.
pub(super) fn render_file_icon(icon: FileIcon, is_viewed: bool) -> impl IntoElement {
    let source = ImageSource::Resource(Resource::Embedded(file_icon_path(icon).into()));
    div()
        .flex_none()
        .w(px(FOLD_CHEVRON_SIZE))
        .flex()
        .justify_center()
        .child(
            img(source)
                .size(px(FILE_ICON_SIZE))
                .when(is_viewed, |icon| icon.opacity(VIEWED_ICON_OPACITY)),
        )
}

/// The accent dot on a file's viewed box saying the file changed since it
/// was marked viewed, ringed in the panel color so it reads on the box.
fn render_changed_dot() -> impl IntoElement {
    div()
        .absolute()
        .top(px(-CHANGED_DOT_OVERHANG))
        .right(px(-CHANGED_DOT_OVERHANG))
        .size(px(CHANGED_DOT_SIZE))
        .rounded_full()
        .border_1()
        .border_color(theme::panel())
        .bg(theme::accent())
}

/// The checkbox state for a folder's viewed state.
fn folder_check_state(state: FolderViewedState) -> CheckState {
    match state {
        FolderViewedState::None => CheckState::Unchecked,
        FolderViewedState::Some => CheckState::Mixed,
        FolderViewedState::All => CheckState::Checked,
    }
}

/// `+12` and `−3` in their columns, right-aligned in a monospace font so
/// digits line up from row to row; a zero leaves its column empty.
fn render_line_counts(counts: LineCounts, columns: CountColumns) -> impl IntoElement {
    let column = |id: &'static str, width: f32, text: Option<String>, color: Rgba| {
        div()
            .flex_none()
            .w(px(width))
            .text_right()
            .text_color(color)
            .children(text.map(|text| NumberFlow::new(id, text)))
    };
    div()
        .flex_none()
        .flex()
        .gap_1()
        .font_family(theme::MONO_FONT)
        .text_size(px(COUNT_FONT_SIZE))
        .child(column(
            "tree-additions",
            columns.additions_width,
            (counts.additions > 0).then(|| format!("+{}", counts.additions)),
            theme::added(),
        ))
        .child(column(
            "tree-deletions",
            columns.deletions_width,
            (counts.deletions > 0).then(|| format!("−{}", counts.deletions)),
            theme::removed(),
        ))
}

/// Width of a count column holding `largest` with its sign.
fn count_width(largest: u64) -> f32 {
    let characters = largest.max(1).to_string().len() + 1;
    f32::from(u16::try_from(characters).unwrap_or(u16::MAX)) * COUNT_CHARACTER_WIDTH
}
