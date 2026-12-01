//! `LeadText`: the text before a file name (a rename's old path and the
//! directory), shaped once when the label renders and painted as much as
//! fits in the width the layout gives it.

use gpui::{
    App, Bounds, ContentMask, FontWeight, Pixels, Point, Rgba, SharedString, TextRun, Window, point,
};

use super::measured_segment::{MeasuredSegment, TextCut};
use super::one_line_text::one_line_text;
use super::path_lead_fit::PathLeadFit;
use super::segment_fit::SegmentFit;
use crate::theme;

/// What stands in for the part of a segment that was cut off.
const ELLIPSIS: &str = "…";

/// A rename's old path and a directory, shaped in the label's font, ready to
/// paint as wide as the layout allows.
pub struct LeadText {
    prefix: Option<ShapedSegment>,
    directory: ShapedSegment,
    ellipsis: Pixels,
    font_size: Pixels,
}

/// What a lead shows at one width: the text and a run per shown segment.
struct ShownLead {
    text: String,
    runs: Vec<TextRun>,
}

/// One segment's text, its style and its measurement.
struct ShapedSegment {
    text: SharedString,
    run: TextRun,
    measured: MeasuredSegment,
}

impl LeadText {
    /// Shapes `prefix` (the subtle old path of a rename) and `directory`
    /// (muted) in the current text style, in the regular weight, each on one
    /// line (control characters shown as spaces).
    pub fn shape(prefix: Option<&str>, directory: &str, window: &Window) -> Self {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let mut base_run = style.to_run(0);
        base_run.font.weight = FontWeight::NORMAL;

        // Each segment in its own color, measured with its cuts.
        let shape_segment = |text: &str, color: Rgba| {
            let text = one_line_text(text);
            let run = TextRun {
                len: text.len(),
                color: color.into(),
                ..base_run.clone()
            };
            let line = window.text_system().shape_line(
                text.clone(),
                font_size,
                std::slice::from_ref(&run),
                None,
            );
            let cuts = text
                .match_indices('/')
                .map(|(index, _)| TextCut::new(index, line.x_for_index(index)))
                .collect();
            ShapedSegment {
                measured: MeasuredSegment::new(line.width, cuts),
                text,
                run,
            }
        };
        let prefix = prefix.map(|prefix| shape_segment(prefix, theme::subtle()));
        let directory = shape_segment(directory, theme::muted());

        // The ellipsis is as wide in either color.
        let ellipsis_run = TextRun {
            len: ELLIPSIS.len(),
            ..directory.run.clone()
        };
        let ellipsis = window
            .text_system()
            .shape_line(ELLIPSIS.into(), font_size, &[ellipsis_run], None)
            .width;
        Self {
            prefix,
            directory,
            ellipsis,
            font_size,
        }
    }

    /// The width of everything, unshortened.
    pub fn width(&self) -> Pixels {
        self.prefix
            .as_ref()
            .map_or(Pixels::ZERO, |prefix| prefix.measured.width())
            + self.directory.measured.width()
    }

    /// Paints what fits in `bounds`, clipped to them: the decision is
    /// `PathLeadFit`'s, made for the width the layout actually gave.
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        // Decide what fits and put it together.
        let shown = self.shown_within(bounds.size.width);
        if shown.text.is_empty() {
            return;
        }

        // Shape and paint the line against the name, never past the given width.
        let line =
            window
                .text_system()
                .shape_line(shown.text.into(), self.font_size, &shown.runs, None);
        let origin = origin_against_name(bounds, line.width);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            line.paint(origin, bounds.size.height, window, cx).ok();
        });
    }

    /// The text that fits in `width`, with a run per shown segment.
    fn shown_within(&self, width: Pixels) -> ShownLead {
        let fit = PathLeadFit::decide(
            self.prefix.as_ref().map(|prefix| &prefix.measured),
            &self.directory.measured,
            self.ellipsis,
            width,
        );
        let mut shown = ShownLead {
            text: String::new(),
            runs: Vec::new(),
        };
        if let Some(prefix) = &self.prefix {
            prefix.append_shown(fit.prefix(), &mut shown);
        }
        self.directory.append_shown(fit.directory(), &mut shown);
        shown
    }
}

/// Where a line `line_width` wide starts in `bounds`: it ends at their right
/// edge, touching the name. A whole lead's room is its text rounded up to a
/// pixel, and a shortened one's is at most as wide as the room (cuts fall
/// only at a `/`), so any slack sits at the left, never before the name.
fn origin_against_name(bounds: Bounds<Pixels>, line_width: Pixels) -> Point<Pixels> {
    point(bounds.right() - line_width, bounds.top())
}

impl ShapedSegment {
    /// Appends what `fit` shows of this segment, with its run.
    fn append_shown(&self, fit: SegmentFit, lead: &mut ShownLead) {
        let shown = match fit {
            SegmentFit::Whole => self.text.to_string(),
            SegmentFit::EndFrom(start) => {
                format!("{ELLIPSIS}{}", self.text.get(start..).unwrap_or_default())
            }
            SegmentFit::Hidden => return,
        };
        lead.runs.push(TextRun {
            len: shown.len(),
            ..self.run.clone()
        });
        lead.text.push_str(&shown);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, point, px, size};

    use super::*;

    /// What a lead paints in some bounds: the text, where it starts, how wide it is.
    struct PaintedLead {
        text: String,
        x: Pixels,
        width: Pixels,
    }

    /// Shapes what `lead` shows in `bounds` and places it as `paint` does.
    fn paint_position(lead: &LeadText, bounds: Bounds<Pixels>, window: &Window) -> PaintedLead {
        let shown = lead.shown_within(bounds.size.width);
        let line = window.text_system().shape_line(
            shown.text.clone().into(),
            lead.font_size,
            &shown.runs,
            None,
        );
        let origin = origin_against_name(bounds, line.width);
        PaintedLead {
            text: shown.text,
            x: origin.x,
            width: line.width,
        }
    }

    /// A lead, whole or shortened, fits its room and ends at its right edge,
    /// touching the name, even when the room is wider than the text.
    #[gpui::test]
    fn shortened_lead_fits_and_touches_the_name(cx: &mut TestAppContext) {
        cx.add_empty_window().update(|window, _| {
            let lead = LeadText::shape(
                Some("old/gadget.rs → "),
                "src/gadgets/widgets/sprockets/",
                window,
            );
            let room = |width: Pixels| Bounds::new(point(px(40.), px(0.)), size(width, px(20.)));

            // Everything, in a room rounded up a pixel as the layout does:
            // the slack sits at the left, not before the name.
            let whole = room(lead.width().ceil());
            let painted = paint_position(&lead, whole, window);
            assert_eq!(
                painted.text,
                "old/gadget.rs → src/gadgets/widgets/sprockets/"
            );
            assert_eq!(painted.x + painted.width, whole.right());
            assert!(painted.x >= whole.left());

            // Half as wide: the old path is gone, the directory keeps its end,
            // painted against the right edge.
            let half = room(lead.width() / 2.);
            let painted = paint_position(&lead, half, window);
            assert!(painted.text.starts_with("…/"), "{}", painted.text);
            assert!(painted.text.ends_with("/sprockets/"), "{}", painted.text);
            assert!(painted.width <= half.size.width);
            assert_eq!(painted.x + painted.width, half.right());
        });
    }

    /// A newline in a folder name shows as a space instead of reaching the shaper.
    #[gpui::test]
    fn newline_in_a_folder_shows_as_a_space(cx: &mut TestAppContext) {
        cx.add_empty_window().update(|window, _| {
            let lead = LeadText::shape(None, "src/odd\nfolder/", window);
            assert_eq!(lead.shown_within(lead.width()).text, "src/odd folder/");
        });
    }
}
