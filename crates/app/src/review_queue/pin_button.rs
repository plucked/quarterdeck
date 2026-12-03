use gpui::{Context, SharedString, div, prelude::*};

use super::ReviewQueue;
use super::sidebar_rendering::QUEUE_ROW_GROUP;
use crate::controls::{IconButton, IconButtonTone};

/// The pin icon, bundled in `assets/icons`.
const PIN_ICON: &str = "icons/pin.svg";

/// Whether a row's pull request is pinned, which decides how its pin button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinMark {
    /// Pinned: the pin always shows, in the accent tint; a click unpins.
    Pinned,
    /// Not pinned: the pin shows only while the row is hovered; a click pins.
    Unpinned,
}

impl PinMark {
    /// The mark of a pull request whose pinned copy is `pinned`.
    pub fn of<T>(pinned: Option<&T>) -> Self {
        match pinned {
            Some(_) => Self::Pinned,
            None => Self::Unpinned,
        }
    }
}

/// A row's pin button for pull request `id`: pins or unpins it without
/// selecting the row (the button stops the click). It always takes its
/// room, so the row never reflows when it appears: an unpinned one is
/// only see-through until the row is hovered. Its debug selector is
/// `queue-pin-{id}`.
pub(super) fn render_pin_button(
    id: u64,
    mark: PinMark,
    cx: &mut Context<ReviewQueue>,
) -> impl IntoElement {
    let (tone, tooltip) = match mark {
        PinMark::Pinned => (IconButtonTone::Accent, "Unpin"),
        PinMark::Unpinned => (IconButtonTone::Quiet, "Pin"),
    };
    let button = IconButton::new(
        SharedString::from(format!("queue-pin-{id}")),
        PIN_ICON,
        tooltip,
    )
    .tone(tone)
    .on_click(cx.listener(move |queue, _, _, cx| queue.toggle_pin(id, cx)));
    div()
        .flex_none()
        .when(mark == PinMark::Unpinned, |slot| {
            slot.opacity(0.)
                .group_hover(QUEUE_ROW_GROUP, |style| style.opacity(1.))
        })
        .child(button)
}
