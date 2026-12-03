use qd_github::RepoRef;

/// What a pull request row shows of its repository before its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowRepositoryLabel {
    /// Nothing (`#12`): the row sits under its repository's header.
    Hidden,
    /// The repository's name (`widgets#12`): a flat row whose repository
    /// name no other shown flat row has under another owner.
    Name,
    /// Owner and name (`octo/widgets#12`): a flat row whose repository name
    /// another shown flat row has under another owner.
    FullName,
}

impl RowRepositoryLabel {
    /// The text before `#number` for `repo`: none, its name, or `owner/name`.
    pub fn text(self, repo: &RepoRef) -> Option<String> {
        match self {
            Self::Hidden => None,
            Self::Name => Some(repo.name.clone()),
            Self::FullName => Some(repo.full_name()),
        }
    }
}
