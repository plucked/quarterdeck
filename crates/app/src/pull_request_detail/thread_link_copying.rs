use std::time::Duration;

use gpui::{ClipboardItem, Context};

use super::copied_thread_link::CopiedThreadLink;
use super::pull_request_detail::PullRequestDetail;

/// How long a conversation's copy-link button shows that its link was copied.
pub(super) const COPIED_LINK_FEEDBACK: Duration = Duration::from_millis(1500);

impl PullRequestDetail {
    /// Puts `link` (the conversation `thread_id`'s page on GitHub) on the
    /// clipboard and shows its copy-link button as copied for
    /// [`COPIED_LINK_FEEDBACK`]; another copy starts the time again.
    pub(super) fn copy_thread_link(
        &mut self,
        thread_id: String,
        link: String,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(link));

        // The confirmation ends by itself; replacing it drops the older timer.
        let clear = cx.spawn(async move |detail, cx| {
            cx.background_executor().timer(COPIED_LINK_FEEDBACK).await;
            detail
                .update(cx, |detail, cx| {
                    detail.review_mut().copied_link = None;
                    cx.notify();
                })
                .ok();
        });
        self.review_mut().copied_link = Some(CopiedThreadLink::new(thread_id, clear));
        cx.notify();
    }

    /// Whether the conversation `thread_id`'s link was just copied.
    pub(super) fn is_thread_link_copied(&self, thread_id: &str) -> bool {
        self.review()
            .copied_link
            .as_ref()
            .is_some_and(|copied| copied.is_for(thread_id))
    }
}
