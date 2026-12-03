use gpui::{
    App, Bounds, ContentMask, IntoElement, Pixels, RenderOnce, SharedString, TextRun, Window,
    canvas, div, point, prelude::*,
};

use super::file_path_label::one_line_text;

/// What stands in for the cropped start.
const ELLIPSIS: &str = "…";

/// One line of text in the inherited text style that, when its room is
/// narrower than the text, keeps its end and replaces the start with an
/// ellipsis (`…dgets`); gpui's own truncation keeps the start instead. It
/// asks for its whole width and may shrink below it (a flex item's
/// `min_w_0`); what fits is decided at paint time, for the width the layout
/// gave, and painted against the right edge, so the text stays next to what
/// follows it. Control characters show as spaces.
#[derive(IntoElement)]
pub struct StartCroppedText {
    text: SharedString,
}

impl StartCroppedText {
    /// The text `text`, cropped from its start when it does not fit.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for StartCroppedText {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let shaped = ShapedText::shape(&self.text, window);
        let width = shaped.width.ceil();
        div().min_w_0().w(width).h(window.line_height()).child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| shaped.paint(bounds, window, cx),
            )
            .size_full(),
        )
    }
}

/// A text shaped once in the inherited style, with where it may be cut.
struct ShapedText {
    text: SharedString,
    run: TextRun,
    font_size: Pixels,
    /// The whole text's width.
    width: Pixels,
    /// The ellipsis' width.
    ellipsis: Pixels,
    /// Every character boundary after the first: its byte index and how
    /// far into the text it lies, in text order.
    cuts: Vec<(usize, Pixels)>,
}

impl ShapedText {
    /// Shapes `text` (on one line) in the window's current text style.
    fn shape(text: &str, window: &Window) -> Self {
        // The whole line, and the position of every character boundary in it.
        let text = one_line_text(text);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let run = style.to_run(text.len());
        let line = window.text_system().shape_line(
            text.clone(),
            font_size,
            std::slice::from_ref(&run),
            None,
        );
        let cuts = text
            .char_indices()
            .skip(1)
            .map(|(index, _)| (index, line.x_for_index(index)))
            .collect();

        // The ellipsis in the same style.
        let ellipsis_run = TextRun {
            len: ELLIPSIS.len(),
            ..run.clone()
        };
        let ellipsis = window
            .text_system()
            .shape_line(ELLIPSIS.into(), font_size, &[ellipsis_run], None)
            .width;
        Self {
            text,
            run,
            font_size,
            width: line.width,
            ellipsis,
            cuts,
        }
    }

    /// What shows in `available`: the whole text, or an ellipsis and the
    /// longest end that fits behind it, or nothing when not even the
    /// ellipsis fits.
    fn shown_within(&self, available: Pixels) -> String {
        if self.width <= available {
            return self.text.to_string();
        }
        // Cuts run from the start, so the first that fits keeps the most.
        let kept_end = self
            .cuts
            .iter()
            .find(|(_, x)| self.ellipsis + (self.width - *x) <= available);
        if let Some((index, _)) = kept_end {
            return format!("{ELLIPSIS}{}", &self.text[*index..]);
        }
        // No end fits: the ellipsis alone, while there is room for it.
        if self.ellipsis <= available {
            ELLIPSIS.to_owned()
        } else {
            String::new()
        }
    }

    /// Paints what fits in `bounds`, against their right edge, clipped to them.
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let shown = self.shown_within(bounds.size.width);
        if shown.is_empty() {
            return;
        }
        let run = TextRun {
            len: shown.len(),
            ..self.run.clone()
        };
        let line = window
            .text_system()
            .shape_line(shown.into(), self.font_size, &[run], None);
        let origin = point(bounds.right() - line.width, bounds.top());
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            line.paint(origin, bounds.size.height, window, cx).ok();
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, px};

    use super::*;

    /// How far apart widths summed by cut and shaped as one line may be.
    const ROUNDING: Pixels = px(0.01);

    /// The whole text shows when it fits; narrower, its end shows behind an
    /// ellipsis and fits; with no room for an ellipsis nothing shows.
    #[gpui::test]
    fn crops_from_the_start(cx: &mut TestAppContext) {
        cx.add_empty_window().update(|window, _| {
            let shaped = ShapedText::shape("octo/widgets", window);
            assert_eq!(shaped.shown_within(shaped.width), "octo/widgets");

            // Half as wide: an end of the text behind the ellipsis, no wider than the room.
            let half = shaped.width / 2.;
            let shown = shaped.shown_within(half);
            assert!(shown.starts_with(ELLIPSIS), "{shown}");
            assert!(shown.ends_with("gets"), "{shown}");
            let line = window.text_system().shape_line(
                shown.clone().into(),
                shaped.font_size,
                &[TextRun {
                    len: shown.len(),
                    ..shaped.run.clone()
                }],
                None,
            );
            // Shaped as one line the sum may differ in float rounding; paint clips it.
            assert!(line.width - half < ROUNDING, "{:?} > {half:?}", line.width);

            // Too narrow for the ellipsis alone.
            assert_eq!(shaped.shown_within(px(0.)), "");
        });
    }
}
