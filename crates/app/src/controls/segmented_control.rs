//! `SegmentedControl`: a row of mutually exclusive options, like a toolbar
//! toggle between "Unified" and "Split".

use gpui::{
    App, ElementId, FontWeight, IntoElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::*, px,
};

use super::NumberFlow;
use crate::theme;

/// Corner radius of an option in the bordered look.
const SEGMENT_CORNER_RADIUS: f32 = 4.;

/// What an option does when clicked.
type SelectHandler = Box<dyn Fn(&mut Window, &mut App)>;

/// How wide the control is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlWidth {
    /// As wide as its labels.
    Fit,
    /// As wide as its container, the options sharing it equally.
    Fill,
}

/// What the control and its selected option are drawn with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlLook {
    /// A bordered box; the selected option filled.
    Bordered,
    /// A borderless capsule; the selected option a filled capsule inside it.
    Quiet,
}

/// One option of a [`SegmentedControl`].
struct SegmentOption {
    label: SharedString,
    is_selected: bool,
    on_select: SelectHandler,
}

/// A row of options of which one is selected, bordered by default or a
/// borderless capsule with [`Self::quiet`]; clicking an option calls its
/// handler (the owner then re-renders with the new selection) and goes no
/// further, like a [`Button`](crate::controls::Button) click.
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    options: Vec<SegmentOption>,
    width: ControlWidth,
    look: ControlLook,
}

impl SegmentedControl {
    /// An empty control; `id` must be unique among its siblings.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            width: ControlWidth::Fit,
            look: ControlLook::Bordered,
        }
    }

    /// Spans the container's width, the options sharing it equally.
    #[must_use]
    pub fn fill_width(mut self) -> Self {
        self.width = ControlWidth::Fill;
        self
    }

    /// A borderless capsule for view navigation on an open canvas.
    #[must_use]
    pub fn quiet(mut self) -> Self {
        self.look = ControlLook::Quiet;
        self
    }

    /// Adds an option, shown selected when `is_selected`.
    pub fn option(
        mut self,
        label: impl Into<SharedString>,
        is_selected: bool,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.options.push(SegmentOption {
            label: label.into(),
            is_selected,
            on_select: Box::new(on_select),
        });
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let width = self.width;
        // The box around the options.
        let control = div()
            .id(self.id)
            .flex()
            .flex_none()
            .text_xs()
            .when(width == ControlWidth::Fill, Styled::w_full);
        let control = match look {
            ControlLook::Bordered => control
                .gap_0p5()
                .p_0p5()
                .rounded_md()
                .bg(theme::sidebar())
                .border_1()
                .border_color(theme::border()),
            ControlLook::Quiet => control.gap_0p5().p_0p5().rounded_full().bg(theme::panel()),
        };
        control.children(self.options.into_iter().enumerate().map(|(index, option)| {
            let label = div()
                .px_2()
                .py_0p5()
                .child(NumberFlow::new("segment-label", option.label));
            let segment = div()
                .id(index)
                .flex()
                .items_center()
                .cursor_pointer()
                .font_weight(FontWeight::MEDIUM)
                .when(width == ControlWidth::Fill, |segment| {
                    segment.flex_1().justify_center()
                });
            let segment = match look {
                ControlLook::Bordered => segment.rounded(px(SEGMENT_CORNER_RADIUS)),
                ControlLook::Quiet => segment.rounded_full(),
            };
            let segment = if option.is_selected {
                segment.bg(theme::surface()).text_color(theme::text())
            } else {
                segment
                    .text_color(theme::muted())
                    .hover(|style| style.text_color(theme::text()))
            };
            segment
                // A clickable row around the control ignores this click.
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    (option.on_select)(window, cx);
                })
                .child(label)
        }))
    }
}
