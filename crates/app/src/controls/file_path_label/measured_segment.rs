//! `MeasuredSegment`: a part of the text before a file name, as wide as the
//! text system shaped it, with the places it may be shortened from.

use gpui::Pixels;

/// A place a shortened segment may start: byte `index` of its text, `x`
/// pixels from the text's start. Every cut is at a `/`, so what is left
/// after it starts with a folder boundary (`/widgets/`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextCut {
    index: usize,
    x: Pixels,
}

impl TextCut {
    /// The cut at byte `index`, `x` pixels into the shaped text.
    pub fn new(index: usize, x: Pixels) -> Self {
        Self { index, x }
    }
}

/// One part of the text before the file name (a rename's old path, the
/// directory), as shaped: its whole width and its cuts in text order.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredSegment {
    width: Pixels,
    cuts: Vec<TextCut>,
}

impl MeasuredSegment {
    /// A segment `width` wide that may be shortened at `cuts` (in text order).
    pub fn new(width: Pixels, cuts: Vec<TextCut>) -> Self {
        Self { width, cuts }
    }

    /// The whole segment's width.
    pub fn width(&self) -> Pixels {
        self.width
    }

    /// Where the longest end of the segment starts that fits in `available`
    /// behind an ellipsis `ellipsis` wide; `None` when no end fits.
    pub fn longest_end_within(&self, ellipsis: Pixels, available: Pixels) -> Option<usize> {
        // Cuts run from the start, so the first that fits keeps the most.
        self.cuts
            .iter()
            .find(|cut| ellipsis + (self.width - cut.x) <= available)
            .map(|cut| cut.index)
    }
}
