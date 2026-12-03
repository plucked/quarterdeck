use std::collections::HashSet;

use gpui::Task;

/// The queue's reading of the pins no fetched list holds, for the session:
/// the read after a refresh while it runs, the pins it asks for, and the
/// pins GitHub did not find.
#[derive(Default)]
pub struct PinnedReadState {
    /// The read in flight; a later refresh's read replaces (cancels) it.
    pub task: Option<Task<()>>,
    /// The ids of the pins that read asks for, until it lands; a merge or
    /// close done here meanwhile takes its id out, so the older answer is
    /// not taken, and a saved selection on one of them waits for it.
    pub awaited: HashSet<u64>,
    /// The pins GitHub answered 404 or 410 for this session: not read
    /// again until a refresh by hand or a new pin, and marked on their rows.
    pub not_found: HashSet<u64>,
}
