use gpui::{AnyElement, ClickEvent, Context, IntoElement, div, prelude::*, px};

use super::pull_request_detail::PullRequestDetail;
use crate::controls::{Button, CheckState, Checkbox, NumberFlow};
use crate::facet_chips::{
    CHIP_HINT, ChipClick, ChipRowClick, CollapsedChipRow, FacetChip, FacetChipRow,
    most_common_values, render_chip_row,
};
use crate::theme;

impl PullRequestDetail {
    /// Kind and type facets stay in a bounded drawer shared by the review navigators.
    pub(super) fn render_filter_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("files-filter-drawer")
            .max_h(gpui::px(200.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::border())
            .child(self.render_kind_row(cx))
            .child(self.render_type_row(cx))
            .child(self.render_filter_summary(cx))
    }

    /// `☐ Hide viewed`: hides viewed files on top of the chips (`V2 Edge` style).
    pub(super) fn render_hide_viewed_switch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_on = self.file_tree().filter().hide_viewed;
        div()
            .id("hide-viewed")
            .flex_none()
            .h(px(22.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(6.))
            .rounded(px(5.))
            .text_size(px(11.))
            .line_height(px(14.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .cursor_pointer()
            .when(is_on, |el| {
                el.bg(theme::pill_active_bg()).text_color(theme::text())
            })
            .when(!is_on, |el| {
                el.text_color(theme::muted())
                    .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
            })
            .on_click(cx.listener(|detail, _, _, cx| detail.toggle_hide_viewed(cx)))
            .child(Checkbox::new(CheckState::from_bool(is_on)))
            .child(if self.side_panel_width() < 260. {
                "Hide"
            } else {
                "Hide viewed"
            })
    }

    /// `Collapse all` while a folder is expanded, else `Expand all`: folds
    /// or unfolds every folder of the tree at once. None for a flat list.
    pub(super) fn render_fold_all_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let tree = self.file_tree();
        if !tree.has_folders() {
            return None;
        }
        let label = match (tree.has_expanded_folder(), self.side_panel_width() < 300.) {
            (true, true) => "Collapse",
            (true, false) => "Collapse all",
            (false, true) => "Expand",
            (false, false) => "Expand all",
        };
        Some(
            Button::new("fold-all-folders", label)
                .ghost()
                .on_click(cx.listener(|detail, _, _, cx| detail.toggle_all_folders(cx))),
        )
    }

    /// The kind chips: Code, Tests, Generated, Moved, Deleted (those present).
    fn render_kind_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.file_tree().filter();
        let chips: Vec<AnyElement> = self
            .file_tree()
            .kind_counts()
            .iter()
            .map(|count| {
                let kind = count.value;
                FacetChip::new(
                    format!("kind-{}", kind.label()),
                    kind.label(),
                    count,
                    filter.kinds.choice_of(&kind),
                )
                .on_click(cx.listener(move |detail, event: &ClickEvent, _, cx| {
                    detail.click_kind(kind, ChipClick::of(event), cx);
                }))
                .into_any_element()
            })
            .collect();
        render_chip_row("Kind", chips)
    }

    /// The type chips in alphabetical order: collapsed, the most common
    /// ones and any picked or hidden; a "more" chip shows the rest.
    fn render_type_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.file_tree().filter();
        let counts = self.file_tree().type_counts();
        let is_expanded = self.file_tree().are_types_expanded();

        // The most common, plus every chip that is set, so a set chip never hides behind "more".
        let most_common = most_common_values(counts);
        let row = CollapsedChipRow::of(counts, &most_common, is_expanded, |value| {
            filter.file_types.is_set(value)
        });

        // The chips that show, then the more / less link when there is more than the collapsed row holds.
        let chip_row = row
            .shown
            .into_iter()
            .fold(FacetChipRow::new("type", "Type"), |chip_row, count| {
                chip_row.chip(count, filter.file_types.choice_of(&count.value), None)
            });
        chip_row
            .more_label(row.more_label)
            .on_chip(cx.listener(|detail, chip: &ChipRowClick, _, cx| {
                detail.click_file_type(&chip.value, chip.click, cx);
            }))
            .on_toggle_more(cx.listener(|detail, _, _, cx| detail.toggle_types_expanded(cx)))
    }

    /// `Showing 312 of 1390 · Moved · Reset` while anything narrows the
    /// files; otherwise how the chips work.
    fn render_filter_summary(&self, cx: &mut Context<Self>) -> AnyElement {
        let parts = self.file_tree().describe_filter();
        if parts.is_empty() {
            return div()
                .text_xs()
                .text_color(theme::subtle())
                .child(CHIP_HINT)
                .into_any_element();
        }
        let (shown, total) = self.file_tree().shown_of_total();
        div()
            .flex()
            .gap_1p5()
            .text_xs()
            .text_color(theme::muted())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(NumberFlow::label(format!(
                        "Showing {shown} of {total} · {}",
                        parts.join(" · ")
                    ))),
            )
            .when(self.file_tree().has_chips_set(), |summary| {
                summary.child(
                    div()
                        .id("filter-reset")
                        .flex_none()
                        .text_color(theme::accent())
                        .cursor_pointer()
                        .on_click(cx.listener(|detail, _, _, cx| detail.clear_filter_chips(cx)))
                        .child("Reset"),
                )
            })
            .into_any_element()
    }
}
