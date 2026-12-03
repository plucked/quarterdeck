use super::queue_lists::QueueLists;

/// Where the selected pull request came from, which decides what a refresh
/// that no longer lists it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionOrigin {
    /// Picked from a list: when it leaves every list (merged, closed,
    /// review done), the selection clears.
    Listed,
    /// Opened from a stack's map although in no list: it stays selected.
    StackLayer,
    /// Reviewed, merged or closed from the app: it stays selected though it leaves
    /// the lists, so the outcome stays in view.
    Finished,
    /// Opened by number or link (the Opened group): it stays selected
    /// though no regular list has it, and after it leaves the Opened group.
    Opened,
    /// Picked in the Pinned tab while no regular list held it (or held by
    /// a pin when a refresh found it in no list): it stays selected like an
    /// opened one, also after it is unpinned.
    Pinned,
}

impl SelectionOrigin {
    /// The origin of selecting pull request `id` from a row: `Listed` when
    /// a regular list holds it, `Pinned` when only the pins do (a refresh
    /// then keeps it selected, also once unpinned), `Listed` otherwise.
    pub fn of_row(lists: &QueueLists, id: u64) -> Self {
        match (lists.find_by_id(id), lists.find_pinned(id)) {
            (None, Some(_)) => Self::Pinned,
            (Some(_), _) | (None, None) => Self::Listed,
        }
    }
}
