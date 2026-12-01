use super::changed_files::ChangedFiles;
use super::review_target::ReviewTarget;

/// What the detail knows when a queue refresh asks it to re-check the shown
/// commits: the input of `RevisionRecheck::decide`.
pub struct RecheckFacts<'detail> {
    /// What the shown pull request's files are of; `None` when nothing shows.
    pub target: Option<&'detail ReviewTarget>,
    /// How far its files are.
    pub files: Option<&'detail ChangedFiles>,
    /// A check of its commits is on its way.
    pub is_checking: bool,
    /// A comment is being written.
    pub is_editing: bool,
    /// GitHub answered that the pull request is gone (404 or 410), and
    /// nothing since (another selection, a newer version of it, a later
    /// successful check) said otherwise.
    pub is_gone: bool,
}
