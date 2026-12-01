//! `IconButton`: a small square button showing one bundled icon, with a
//! tooltip naming what it does.

use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::*, px, svg,
};

use super::TextTooltip;
use crate::theme;

/// The clickable square, as tall as a compact text button's row.
const ICON_BUTTON_SIZE: f32 = 22.;
/// The icon inside the square.
const ICON_SIZE: f32 = 14.;
/// The hover group of an icon button: hovering the square brightens its icon.
const ICON_BUTTON_GROUP: &str = "icon-button";

/// What a button does when clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// How an icon button is colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonTone {
    /// A muted icon; a clickable one turns to the text color on a hover fill
    /// under the pointer: the usual look.
    Quiet,
    /// An accent icon on an accent tint, kept under the pointer: the action
    /// is on, or just happened (the pointer is usually still there).
    Accent,
}

/// A small square button holding one icon (an asset path served by
/// `BundledIcons`, tinted by the tone) and a tooltip saying what it does.
/// `id` must be unique among its siblings; it is also the button's debug
/// selector in tests, and `{id}:{icon}:{tone:?}` the icon's (what is drawn).
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: SharedString,
    tooltip: SharedString,
    tone: IconButtonTone,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            tooltip: tooltip.into(),
            tone: IconButtonTone::Quiet,
            on_click: None,
        }
    }

    /// Colors it as `tone` says.
    #[must_use]
    pub fn tone(mut self, tone: IconButtonTone) -> Self {
        self.tone = tone;
        self
    }

    #[must_use]
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let tone = self.tone;
        let (icon_color, background) = match tone {
            IconButtonTone::Quiet => (theme::muted(), None),
            IconButtonTone::Accent => (theme::accent(), Some(theme::selected())),
        };
        let is_clickable = self.on_click.is_some();

        // The icon, brightening with the square's hover when it is quiet and clickable.
        let icon = svg()
            .debug_selector(|| format!("{}:{}:{tone:?}", self.id, self.icon))
            .path(self.icon)
            .size(px(ICON_SIZE))
            .text_color(icon_color)
            .when(is_clickable && tone == IconButtonTone::Quiet, |icon| {
                icon.group_hover(ICON_BUTTON_GROUP, |style| style.text_color(theme::text()))
            });

        // The square: a hover fill only for a clickable quiet button, so an
        // accent tint stays visible under the pointer.
        let square = div()
            .debug_selector(|| self.id.to_string())
            .id(self.id)
            .group(ICON_BUTTON_GROUP)
            .flex_none()
            .size(px(ICON_BUTTON_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .when_some(background, Styled::bg)
            .tooltip(TextTooltip::builder(self.tooltip))
            .child(icon);
        let square = match (is_clickable, tone) {
            (true, IconButtonTone::Quiet) => square.hover(|style| style.bg(theme::hover())),
            (true, IconButtonTone::Accent) | (false, _) => square,
        };
        match self.on_click {
            Some(handler) => square.cursor_pointer().on_click(move |event, window, cx| {
                cx.stop_propagation();
                handler(event, window, cx);
            }),
            None => square,
        }
    }
}
