use qd_github::PullRequest;

/// What looking for a selection saved before the relaunch came up with,
/// for [`super::selection_restore::SelectionRestore::decide`].
#[derive(Debug, PartialEq, Eq)]
pub enum RestoreCandidate<'found> {
    /// The pull request, found in a list or cached on its own.
    Found(&'found PullRequest),
    /// A pin not read yet (its placeholder: the cached row went), while
    /// the read of the pins after a refresh asks for it: it may bring it.
    PinBeingRead,
    /// Not found.
    Missing,
}
