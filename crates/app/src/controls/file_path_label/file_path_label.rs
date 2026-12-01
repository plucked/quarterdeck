//! `FilePathLabel`: a file path on one line that keeps the file name when
//! the row is too narrow, shortening the directory from its start instead.

use gpui::{
    App, ElementId, FontWeight, IntoElement, Pixels, RenderOnce, SharedString, Window, canvas, div,
    prelude::*,
};

use super::lead_text::LeadText;
use super::one_line_text::one_line_text;
use super::rename_prefix::{RENAME_ARROW, rename_prefix};
use crate::controls::TextTooltip;
use crate::file_path_parts::FilePathParts;
use crate::theme;

/// A file path as its directory (muted) and its file name (medium weight,
/// text color) on one line, after a rename's old path (subtle) when given.
/// A move that keeps the name shows only the old directory (`rename_prefix`).
/// When the row is too narrow, the old path gives way first, then the
/// directory, each shortened from its start behind an ellipsis at a `/`
/// (`…/widgets/` + `gadget.rs`), kept against the name; the name keeps its
/// whole width while the row has it, and is cut at its end only when it
/// alone is wider. The whole path shows in a tooltip on hover.
///
/// The name is a text element that never shrinks (but never grows past the
/// label); the text before it is painted from a canvas for the width that is
/// left, so the decision is made at the width the layout actually gave.
#[derive(IntoElement)]
pub struct FilePathLabel {
    id: ElementId,
    path: SharedString,
    renamed_from: Option<SharedString>,
}

impl FilePathLabel {
    /// The label for `path`.
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            renamed_from: None,
        }
    }

    /// Shows `previous` before the path, for a renamed file.
    #[must_use]
    pub fn renamed_from(mut self, previous: impl Into<SharedString>) -> Self {
        self.renamed_from = Some(previous.into());
        self
    }
}

impl FilePathLabel {
    /// How wide the file name is drawn in the current text style, as the
    /// label draws it (one line, medium weight): the room a row keeps for
    /// it, so the name gives way last (the diff file header).
    pub fn name_width(&self, window: &Window) -> Pixels {
        let name = one_line_text(FilePathParts::of(&self.path).name());
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let mut run = style.to_run(name.len());
        run.font.weight = FontWeight::MEDIUM;
        window
            .text_system()
            .shape_line(name, font_size, &[run], None)
            .width
    }
}

impl RenderOnce for FilePathLabel {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // Split the path and shape what goes before the name; the tooltip
        // keeps the real paths.
        let parts = FilePathParts::of(&self.path);
        let name = one_line_text(parts.name());
        let prefix = self
            .renamed_from
            .as_ref()
            .map(|previous| rename_prefix(previous, &self.path));
        let full_path = match &self.renamed_from {
            Some(previous) => format!("{previous}{RENAME_ARROW}{}", self.path),
            None => self.path.to_string(),
        };
        let lead = LeadText::shape(prefix.as_deref(), parts.directory(), window);
        let lead_width = lead.width().ceil();

        // The text before the name shrinks first; the name keeps its width up
        // to the label's.
        let lead_id = self.id.clone();
        let name_id = self.id.clone();
        div()
            .id(self.id)
            .min_w_0()
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .tooltip(TextTooltip::builder(full_path))
            .child(
                div()
                    .debug_selector(move || format!("{lead_id}-lead"))
                    .min_w_0()
                    .w(lead_width)
                    .h(window.line_height())
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, (), window, cx| lead.paint(bounds, window, cx),
                        )
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || format!("{name_id}-name"))
                    .flex_shrink_0()
                    .min_w_0()
                    .max_w_full()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text())
                    .child(name),
            )
    }
}
