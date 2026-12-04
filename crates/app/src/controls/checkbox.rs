//! `Checkbox`: a small drawn checkbox (checked, unchecked or mixed) for
//! viewed marks and options.

use gpui::{App, IntoElement, RenderOnce, Window, div, prelude::*, px, svg};

use crate::theme;

/// Edge length of the box.
const BOX_SIZE: f32 = 14.;
/// Corner radius of the box.
const BOX_CORNER_RADIUS: f32 = 3.;
/// Icon size of the bundled check mark inside the `12px` inner box.
const CHECK_ICON_SIZE: f32 = 10.;

/// Whether a checkbox is ticked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    /// Some of what it stands for is ticked (a folder).
    Mixed,
}

impl CheckState {
    /// Checked when `is_checked`, else unchecked.
    pub fn from_bool(is_checked: bool) -> Self {
        if is_checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// A drawn checkbox; its owner wraps it in whatever takes the click.
#[derive(IntoElement)]
pub struct Checkbox {
    state: CheckState,
}

impl Checkbox {
    pub fn new(state: CheckState) -> Self {
        Self { state }
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let filled = self.state != CheckState::Unchecked;
        div()
            .flex_none()
            .size(px(BOX_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(BOX_CORNER_RADIUS))
            .border_1()
            .when(filled, |checkbox| {
                checkbox.bg(theme::accent()).border_color(theme::accent())
            })
            .when(!filled, |checkbox| checkbox.border_color(theme::subtle()))
            .map(|checkbox| match self.state {
                CheckState::Unchecked => checkbox,
                CheckState::Checked => checkbox.child(
                    svg()
                        .path("icons/check.svg")
                        .size(px(CHECK_ICON_SIZE))
                        .text_color(theme::on_accent()),
                ),
                CheckState::Mixed => checkbox.child(
                    div()
                        .w(px(7.))
                        .h(px(1.5))
                        .rounded_full()
                        .bg(theme::on_accent()),
                ),
            })
    }
}
