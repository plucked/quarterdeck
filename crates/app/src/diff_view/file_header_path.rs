use gpui::{AnyElement, App, IntoElement, RenderOnce, Window, div, prelude::*, px};

use super::tree_locate_button::{TREE_LOCATE_BUTTON_SIZE, TreeLocateButton};
use crate::controls::FilePathLabel;

/// Space between the path and the tree button.
const PATH_GAP: f32 = 4.;

/// The diff file header's path part: the path label with the button
/// showing the file in the tree right after it, and optionally a pill after
/// them (the "Changed" mark). The path starts at the room the file name and
/// the button need, measured when it renders, and grows into the rest of
/// the row, which the directory takes; in a narrow row the directory gives
/// way, and the name only when the row cannot hold it at all.
///
/// The pill shows whole or not at all, by one rule of the same layout pass:
/// path and pill share a wrapping line exactly one line high whose overflow
/// is clipped, so the pill stays on it only while the path's room for the
/// name plus the whole pill fit; otherwise it wraps onto the hidden second
/// line and the path, so the directory, takes its room.
#[derive(IntoElement)]
pub struct FileHeaderPath {
    index: usize,
    label: FilePathLabel,
    locate: TreeLocateButton,
    pill: Option<AnyElement>,
}

impl FileHeaderPath {
    /// The path part of file `index`'s header.
    pub fn new(index: usize, label: FilePathLabel, locate: TreeLocateButton) -> Self {
        Self {
            index,
            label,
            locate,
            pill: None,
        }
    }

    /// Shows `pill` after the path when it fits whole beside the whole name.
    #[must_use]
    pub fn pill(mut self, pill: impl IntoElement) -> Self {
        self.pill = Some(pill.into_any_element());
        self
    }
}

impl RenderOnce for FileHeaderPath {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // The name and the button, measured in the header's text style; one
        // line is as high as the text or the button, whichever is higher.
        let name_room =
            self.label.name_width(window).ceil() + px(PATH_GAP + TREE_LOCATE_BUTTON_SIZE);
        let line_height = window.line_height().max(px(TREE_LOCATE_BUTTON_SIZE));
        let index = self.index;
        div()
            .debug_selector(move || format!("file-header-path-{index}"))
            .flex_1()
            .min_w_0()
            .h(line_height)
            .flex()
            .flex_wrap()
            .content_start()
            .items_center()
            .overflow_hidden()
            .child(
                div()
                    .flex_basis(name_room)
                    .flex_grow()
                    .flex_shrink()
                    .min_w_0()
                    .h(line_height)
                    .flex()
                    .items_center()
                    .gap(px(PATH_GAP))
                    .child(self.label)
                    .child(self.locate),
            )
            .children(self.pill)
    }
}
