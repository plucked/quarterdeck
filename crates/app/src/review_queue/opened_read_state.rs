use std::collections::HashMap;
use std::time::Instant;

use gpui::Task;

/// The queue's re-reads of opened pull requests, for the session: the one
/// in flight, the pull request it asks for, and when each was last read.
#[derive(Default)]
pub struct OpenedReadState {
    /// The re-read in flight; a later one replaces (cancels) it.
    pub task: Option<Task<()>>,
    /// The id of the pull request that re-read asks for, until it lands; a
    /// merge or close done here meanwhile takes it out, so the older
    /// answer is not taken.
    pub awaited: Option<u64>,
    /// When each opened pull request was last read from GitHub this
    /// session, so picking it again within a minute asks nothing.
    pub read_at: HashMap<u64, Instant>,
}

impl OpenedReadState {
    /// Drops the re-read in flight when it asks for pull request `id`: a
    /// merge or close of it done here is newer news than its answer.
    pub fn drop_read_of(&mut self, id: u64) {
        if self.awaited == Some(id) {
            self.awaited = None;
            self.task = None;
        }
    }
}
