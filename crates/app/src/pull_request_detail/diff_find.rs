use std::rc::Rc;

use gpui::{Entity, Subscription, Task};

use super::diff_find_matches::{DiffFindMatch, DiffFindMatches};
use super::diff_find_scope::DiffFindScope;
use super::diff_find_start::DiffFindStart;
use super::run_cancel::RunCancel;
use crate::diff_view::DiffMatchReveal;
use crate::text_area::TextArea;

/// A Find search running on the background executor. Dropping it (a new
/// keystroke, a rebuild that changed the shown files, closing the bar)
/// drops the task, so its result is never applied, and sets the flag the
/// scan checks between files, so it stops early.
pub(super) struct DiffFindSearch {
    /// Which match the result selects; a rescope while it runs keeps it.
    pub start: DiffFindStart,
    pub _task: Task<()>,
    pub _cancel: RunCancel,
}

/// The open Find bar: its query, the matches in every file of the shown
/// diff and the selected one.
pub(super) struct DiffFind {
    pub input: Entity<TextArea>,
    pub matches: DiffFindMatches,
    pub current: usize,
    /// Consumed by the matching code cell once its exact wrapped position has been laid out.
    pub reveal: Rc<DiffMatchReveal>,
    pub search: Option<DiffFindSearch>,
    /// What the latest search covers (running or done): rows rebuilt with
    /// another scope search again.
    pub searched: DiffFindScope,
    /// The rows were rebuilt: compare the scope after the rebuild.
    pub rows_changed: bool,
    pub _subscriptions: [Subscription; 2],
}

impl DiffFind {
    /// The selected occurrence, if there are any.
    pub fn current_match(&self) -> Option<&DiffFindMatch> {
        self.matches.get(self.current)
    }
}
