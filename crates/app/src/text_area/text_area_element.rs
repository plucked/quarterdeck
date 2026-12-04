use gpui::{
    App, AvailableSpace, Bounds, ContentMask, ElementId, ElementInputHandler, Entity, Focusable,
    GlobalElementId, Hsla, IntoElement, LayoutId, PaintQuad, Pixels, Point, ShapedLine,
    SharedString, Size, Style, TextAlign, TextRun, TextStyle, Window, fill, point, prelude::*, px,
    relative, size, transparent_black,
};

use super::rich_line_runs::rich_line_runs;
use super::text_area::TextArea;
use super::text_area_layout::TextAreaLayout;
use crate::theme;
use qd_markdown::RichDocument;

/// Width of the caret.
const CARET_WIDTH: f32 = 1.5;
/// Width used to measure before the real width is known.
const FALLBACK_WIDTH: f32 = 400.;
/// The glyph Rich text shows for a quote marker.
const QUOTE_BAR: char = '│';

/// The element of a [`TextArea`]: as tall as its wrapped text, painting the
/// selection, the text and the caret, and taking the system's text input
/// while the area is focused.
pub struct TextAreaElement {
    area: Entity<TextArea>,
}

impl TextAreaElement {
    pub fn new(area: Entity<TextArea>) -> Self {
        Self { area }
    }
}

/// What prepaint computed for paint.
pub struct TextAreaPaint {
    layout: TextAreaLayout,
    origin: Point<Pixels>,
    selection: Vec<PaintQuad>,
    caret: Option<PaintQuad>,
}

impl IntoElement for TextAreaElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = TextAreaPaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        // As wide as the parent, as tall as the text wrapped to that width.
        let (text, color) = shown_text(self.area.read(cx), window);
        let text_style = window.text_style();
        let rich = self.area.read(cx).markdown.rich.clone();
        let single_line = self.area.read(cx).is_single_line();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, _| {
                let width = known.width.unwrap_or(match available.width {
                    AvailableSpace::Definite(width) => width,
                    AvailableSpace::MinContent | AvailableSpace::MaxContent => px(FALLBACK_WIDTH),
                });
                let wrap_width = (!single_line).then_some(width);
                let layout = shape(
                    &text,
                    color,
                    &text_style,
                    rich.as_deref(),
                    wrap_width,
                    window,
                );
                Size {
                    width,
                    height: layout.height,
                }
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // Shape for the real width, then place the selection and the caret.
        let area = self.area.read(cx);
        let (text, color) = shown_text(area, window);
        let layout = shape(
            &text,
            color,
            &window.text_style(),
            area.markdown.rich.as_deref(),
            (!area.is_single_line()).then_some(bounds.size.width),
            window,
        );
        let is_empty = area.text().is_empty();
        // Single-line fields keep the caret visible without changing their measured height.
        let caret_offset = area.to_visible(area.cursor_offset());
        let caret_position = layout.position_for_offset(caret_offset);
        let origin = visible_origin(area, bounds, caret_position);
        let selected = area.visible_range(&area.selected_range);
        let selection = if selected.is_empty() || is_empty {
            Vec::new()
        } else {
            layout
                .selection_rects(&selected, bounds.size.width)
                .into_iter()
                .map(|rect| {
                    fill(
                        Bounds::new(origin + rect.origin, rect.size),
                        theme::text_selection(),
                    )
                })
                .collect()
        };
        let caret = (selected.is_empty() && area.is_focused(window)).then(|| {
            fill(
                Bounds::new(
                    origin + caret_position,
                    size(px(CARET_WIDTH), layout.line_height),
                ),
                theme::accent(),
            )
        });
        TextAreaPaint {
            layout,
            origin,
            selection,
            caret,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Typing reaches the area through the system's input handler while it is focused.
        let focus = self.area.read(cx).focus_handle(cx);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.area.clone()),
            cx,
        );

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            // The selection under the text, then each line, then the caret.
            for quad in prepaint.selection.drain(..) {
                window.paint_quad(quad);
            }
            let layout = &prepaint.layout;
            for (index, lead) in &layout.leads {
                let top = layout.tops.get(*index).copied().unwrap_or_default();
                lead.paint(
                    point(prepaint.origin.x, prepaint.origin.y + top),
                    layout.line_height,
                    window,
                    cx,
                )
                .ok();
            }
            for ((line, top), indent) in layout.lines.iter().zip(&layout.tops).zip(&layout.indents)
            {
                line.paint(
                    point(prepaint.origin.x + *indent, prepaint.origin.y + *top),
                    layout.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
            if let Some(caret) = prepaint.caret.take() {
                window.paint_quad(caret);
            }
        });

        // Keep this frame's layout for hit tests and the input method.
        let layout = std::mem::take(&mut prepaint.layout);
        self.area.update(cx, |area, _| {
            area.last_layout = Some(layout);
            area.last_bounds = Some(Bounds::new(prepaint.origin, bounds.size));
        });
    }
}

/// The text to draw: the text, or the placeholder (muted) while empty.
fn shown_text(area: &TextArea, window: &Window) -> (SharedString, Hsla) {
    if area.text().is_empty() {
        (area.placeholder().clone(), theme::muted().into())
    } else {
        (
            SharedString::from(area.displayed_text()),
            window.text_style().color,
        )
    }
}

/// Shapes `text` line by line, wrapped to `width`.
fn shape(
    text: &str,
    color: Hsla,
    style: &TextStyle,
    rich: Option<&RichDocument>,
    width: Option<Pixels>,
    window: &mut Window,
) -> TextAreaLayout {
    let font_size = style.font_size.to_pixels(window.rem_size());
    let line_height = style.line_height_in_pixels(window.rem_size());
    let mut layout = TextAreaLayout {
        line_height,
        ..TextAreaLayout::default()
    };

    // One wrapped line per `\n`-separated line, stacked from the top. The leads are in display
    // order, so one cursor walks them beside the lines.
    let mut leads = rich
        .map_or(&[][..], RichDocument::row_leads)
        .iter()
        .peekable();
    let mut start = 0;
    for line_text in text.split('\n') {
        // A lazy line inside a quote or item is drawn after its block's prefix, and wraps
        // in the room left beside it.
        while leads.next_if(|lead| lead.line_start < start).is_some() {}
        let lead = leads
            .next_if(|lead| lead.line_start == start)
            .zip(rich)
            .map(|(lead, rich)| shape_lead(&rich.text[lead.prefix.clone()], color, style, window));
        let indent = lead.as_ref().map_or(px(0.), |lead| lead.width);
        let line_width = width.map(|width| (width - indent).max(px(1.)));
        let run = TextRun {
            len: line_text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = rich.map_or_else(
            || vec![run.clone()],
            |rich| rich_line_runs(rich, start..start + line_text.len(), &run),
        );
        let shaped = window
            .text_system()
            .shape_text(
                SharedString::from(line_text.to_owned()),
                font_size,
                &runs,
                line_width,
                None,
            )
            .ok()
            .and_then(|mut lines| (!lines.is_empty()).then(|| lines.remove(0)));
        let Some(shaped) = shaped else {
            continue;
        };
        if let Some(lead) = lead {
            layout.leads.push((layout.lines.len(), lead));
        }
        layout.indents.push(indent);
        layout.tops.push(layout.height);
        layout.height += shaped.size(line_height).height;
        layout.ranges.push(start..start + line_text.len());
        layout.lines.push(shaped);
        start += line_text.len() + 1;
    }
    layout.height = layout.height.max(line_height);
    layout
}

/// Shapes a block prefix shown before a lazy line: its quote bars in the text color, every
/// other glyph (a list marker, a number) invisible, so the line is indented like the block's
/// content and shows the quote it is in.
fn shape_lead(prefix: &str, color: Hsla, style: &TextStyle, window: &mut Window) -> ShapedLine {
    let font_size = style.font_size.to_pixels(window.rem_size());
    let runs = prefix
        .chars()
        .map(|character| TextRun {
            len: character.len_utf8(),
            font: style.font(),
            color: match character {
                QUOTE_BAR => color,
                _ => transparent_black(),
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        })
        .collect::<Vec<_>>();
    window.text_system().shape_line(
        SharedString::from(prefix.to_owned()),
        font_size,
        &runs,
        None,
    )
}

/// Shifts a single-line field just enough to reveal its caret inside the clipping bounds.
fn visible_origin(area: &TextArea, bounds: Bounds<Pixels>, caret: Point<Pixels>) -> Point<Pixels> {
    if !area.is_single_line() {
        return bounds.origin;
    }
    let offset = (caret.x + px(CARET_WIDTH) - bounds.size.width).max(px(0.));
    bounds.origin - point(offset, px(0.))
}
