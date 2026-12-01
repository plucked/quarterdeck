use super::open_target::OpenTarget;

/// A pull request opened this session through an "Open …" row: the target
/// as typed, and the id of the pull request GitHub answered with. A
/// renamed or transferred repository answers under its new name, so the
/// typed reference is matched to the opened pull request by this id, not
/// by its name: its row then goes, and opening it again selects that pull
/// request without asking GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTarget {
    pub target: OpenTarget,
    pub pull_request_id: u64,
}

impl ResolvedTarget {
    /// The id of the pull request `target` was opened as this session, if it was.
    pub fn id_of(resolved: &[Self], target: &OpenTarget) -> Option<u64> {
        resolved
            .iter()
            .find(|known| known.target.is_same_as(target))
            .map(|known| known.pull_request_id)
    }
}
