//! `ReviewVerdictBadge`: a small round mark saying how the viewer last
//! reviewed a pull request.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, RenderOnce, Rgba, Window, div, prelude::*, px, svg,
};
use qd_cache::QueueTab;
use qd_github::ViewerReview;

use crate::controls::{Pill, PillStyle, TextTooltip};
use crate::theme;

/// Diameter of the badge.
const BADGE_SIZE: f32 = 14.;
/// Size of the icon inside it.
const CHECK_ICON_SIZE: f32 = 9.;

/// The viewer's latest review as a 14 px circle: a check on the success
/// color (approved), a cross on the danger color (changes requested), three
/// dots on a quiet ring (commented) or a dash on a faint ring (dismissed);
/// hovering says it in words.
#[derive(IntoElement)]
pub struct ReviewVerdictBadge {
    listed_in: Option<QueueTab>,
    review: ViewerReview,
}

impl ReviewVerdictBadge {
    /// A previous verdict in the queue, labeled "Review again" on a pending request.
    /// An unlisted stack layer shows its last verdict.
    pub fn new(listed_in: Option<QueueTab>, review: ViewerReview) -> Self {
        Self { listed_in, review }
    }
}

/// Fill, tooltip, and centered vector/glyph mark for `review`.
fn look_of(review: ViewerReview) -> (Option<Rgba>, &'static str, AnyElement) {
    match review {
        ViewerReview::Approved => (
            Some(theme::success()),
            "You approved",
            svg()
                .path("icons/check.svg")
                .size(px(CHECK_ICON_SIZE))
                .text_color(theme::on_label())
                .into_any_element(),
        ),
        ViewerReview::ChangesRequested => (
            Some(theme::danger()),
            "You requested changes",
            div()
                .text_size(px(10.))
                .line_height(px(12.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::on_label())
                .child("×")
                .into_any_element(),
        ),
        ViewerReview::Commented => (
            None,
            "You commented",
            div()
                .flex()
                .items_center()
                .gap(px(1.5))
                .children((0..3).map(|_| div().size(px(2.)).rounded_full().bg(theme::muted())))
                .into_any_element(),
        ),
        ViewerReview::Dismissed => (
            None,
            "Your review was dismissed",
            div()
                .w(px(6.))
                .h(px(1.5))
                .rounded_full()
                .bg(theme::subtle())
                .into_any_element(),
        ),
    }
}

impl RenderOnce for ReviewVerdictBadge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (fill, words, mark) = look_of(self.review);
        let badge = div()
            .id("review-verdict")
            .flex_none()
            .tooltip(TextTooltip::builder(words));
        if self.listed_in == Some(QueueTab::ReviewRequested) {
            return badge.child(Pill::new("Review again", PillStyle::Outlined).compact());
        }
        badge
            .size(px(BADGE_SIZE))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .map(|badge| match fill {
                Some(fill) => badge.bg(fill),
                None => badge.border_1().border_color(theme::border_strong()),
            })
            .child(mark)
    }
}
