use gpui::Task;

/// A stack layer being fetched because it is in no list. Its answer is
/// taken through the session's finishes here when it lands, so it holds
/// nothing of them itself, and replacing an opening loses none.
pub struct OpeningLayer {
    pub number: u64,
    pub _task: Task<()>,
}

impl OpeningLayer {
    /// The opening of layer `number`, run by `task`.
    pub fn new(number: u64, task: Task<()>) -> Self {
        Self {
            number,
            _task: task,
        }
    }
}
