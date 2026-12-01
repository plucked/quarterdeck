use gpui::Task;

/// The conversation whose link was just copied, while its copy-link button
/// shows it as copied. It holds the timer that ends that; dropping it (a
/// later copy, or the review changing) cancels the timer.
pub struct CopiedThreadLink {
    thread_id: String,
    _clear: Task<()>,
}

impl CopiedThreadLink {
    /// The link of the conversation `thread_id` was copied; `clear` ends the
    /// confirmation when its time is up.
    pub fn new(thread_id: String, clear: Task<()>) -> Self {
        Self {
            thread_id,
            _clear: clear,
        }
    }

    /// Whether it is the conversation `thread_id`'s link.
    pub fn is_for(&self, thread_id: &str) -> bool {
        self.thread_id == thread_id
    }
}
