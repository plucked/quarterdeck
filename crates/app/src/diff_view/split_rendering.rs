use gpui::{AnyElement, Div, IntoElement, div, prelude::*, px};
use qd_diff::{DiffHunk, DiffLine, SplitRow};
use qd_syntax::DiffSyntax;

use super::diff_cell_rendering::{render_code, render_gutter, render_marker, render_row};
use super::file_card_rendering::frame_file_row;
use super::{CodeCells, DiffRowStyle, DiffSide};
use crate::theme;

/// One row of a side-by-side diff: the old line (left) beside the new line
/// (right) of hunk `hunk_index`, each half with its own gutter, in syntax
/// colors when known. Both halves share the row, so wrapped lines keep the
/// sides aligned, and scrolled lines shift together.
pub fn render_split_row(
    hunk: &DiffHunk,
    hunk_index: usize,
    row: SplitRow,
    syntax: Option<&DiffSyntax>,
    style: DiffRowStyle,
    cells: &CodeCells,
    decorate: impl Fn(DiffSide, &DiffLine, Div) -> AnyElement,
) -> Div {
    let half = |line_index: Option<usize>, side: DiffSide| {
        let half = render_half(hunk, hunk_index, line_index, side, syntax, style, cells);
        match line_index.and_then(|line| hunk.lines.get(line)) {
            Some(line) => decorate(side, line, half),
            None => half.into_any_element(),
        }
    };
    frame_file_row(
        div()
            .flex()
            .child(half(row.old, DiffSide::Old))
            .child(render_divider())
            .child(half(row.new, DiffSide::New)),
        style.is_current,
    )
}

/// One half of a split row: a gutter, the marker and the text of line
/// `line_index`, or an empty filler when this side has none.
fn render_half(
    hunk: &DiffHunk,
    hunk_index: usize,
    line_index: Option<usize>,
    side: DiffSide,
    syntax: Option<&DiffSyntax>,
    style: DiffRowStyle,
    cells: &CodeCells,
) -> Div {
    let line = line_index.and_then(|line_index| hunk.lines.get(line_index));
    let half = render_row(line.map(|line| line.kind)).flex_1().min_w_0();
    let (Some(line), Some(line_index)) = (line, line_index) else {
        return half;
    };
    let number = match side {
        DiffSide::Old | DiffSide::Unified => line.old_number,
        DiffSide::New => line.new_number,
    };
    let spans = syntax.map_or(&[][..], |syntax| syntax.spans(hunk_index, line_index));
    let gutter_id = match side {
        DiffSide::Old | DiffSide::Unified => "old-line",
        DiffSide::New => "new-line",
    };
    half.child(render_gutter(gutter_id, number, style.gutter_width))
        .child(render_marker(line.kind))
        .child(render_code(line, spans, style, cells, side))
}

fn render_divider() -> impl IntoElement {
    div().flex_none().w(px(1.)).bg(theme::border())
}
