use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use qd_github::RepoRef;

use super::row_placement::RowPlacement;
use super::row_repository_label::RowRepositoryLabel;

/// The repository names the shown flat rows (the Opened group, the Pinned
/// tab) hold under more than one owner: those rows name the owner too, so
/// `octo/widgets#1` and `fork/widgets#9` can be told apart. Worked out once
/// when the rows are rebuilt, read when a row is drawn.
#[derive(Debug, Default)]
pub(super) struct FlatRepositoryNames {
    /// The shared names, lowercase.
    shared: HashSet<String>,
}

impl FlatRepositoryNames {
    /// The names among `repositories` (those of the shown flat rows, a
    /// repository as often as it has rows) that two or more owners have;
    /// owners and names compare ignoring case, as GitHub does.
    pub fn of<'a>(repositories: impl IntoIterator<Item = &'a RepoRef>) -> Self {
        // The first owner seen per name; a second, other owner shares the name.
        let mut owners: HashMap<String, String> = HashMap::new();
        let mut shared = HashSet::new();
        for repo in repositories {
            let owner = repo.owner.to_ascii_lowercase();
            match owners.entry(repo.name.to_ascii_lowercase()) {
                Entry::Vacant(entry) => {
                    entry.insert(owner);
                }
                Entry::Occupied(entry) if *entry.get() != owner => {
                    shared.insert(entry.key().clone());
                }
                Entry::Occupied(_) => {}
            }
        }
        Self { shared }
    }

    /// What a row at `placement` shows of `repo` before its number: the one
    /// decision behind every pull request row's `#12`, `widgets#12` and
    /// `octo/widgets#12`. Under a header nothing; flat, the name, or owner
    /// and name when another shown flat row has that name under another
    /// owner.
    pub fn label(&self, placement: RowPlacement, repo: &RepoRef) -> RowRepositoryLabel {
        match placement {
            RowPlacement::UnderHeader => RowRepositoryLabel::Hidden,
            RowPlacement::Flat if self.shared.contains(&repo.name.to_ascii_lowercase()) => {
                RowRepositoryLabel::FullName
            }
            RowPlacement::Flat => RowRepositoryLabel::Name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(owner: &str, name: &str) -> RepoRef {
        RepoRef {
            owner: owner.into(),
            name: name.into(),
        }
    }

    /// Flat rows of one repository, however many, show its name alone.
    #[test]
    fn a_single_repository_shows_its_name() {
        let widgets = repo("octo", "widgets");
        let names = FlatRepositoryNames::of([&widgets, &widgets, &repo("octo", "gizmos")]);
        let label = names.label(RowPlacement::Flat, &widgets);
        assert_eq!(label, RowRepositoryLabel::Name);
        assert_eq!(label.text(&widgets).as_deref(), Some("widgets"));
    }

    /// One name under two owners shows owner and name on both; other names
    /// stay short; case does not make another owner.
    #[test]
    fn the_same_name_under_two_owners_shows_the_owners() {
        let octo = repo("octo", "widgets");
        let fork = repo("fork", "Widgets");
        let gizmos = repo("octo", "gizmos");
        let names = FlatRepositoryNames::of([&octo, &gizmos, &fork, &repo("OCTO", "gizmos")]);
        for repository in [&octo, &fork] {
            assert_eq!(
                names.label(RowPlacement::Flat, repository),
                RowRepositoryLabel::FullName
            );
        }
        assert_eq!(
            RowRepositoryLabel::FullName.text(&fork).as_deref(),
            Some("fork/Widgets")
        );
        assert_eq!(
            names.label(RowPlacement::Flat, &gizmos),
            RowRepositoryLabel::Name
        );
    }

    /// A row under its repository's header shows only its number, whatever
    /// the flat rows hold.
    #[test]
    fn grouped_rows_stay_unchanged() {
        let octo = repo("octo", "widgets");
        let names = FlatRepositoryNames::of([&octo, &repo("fork", "widgets")]);
        let label = names.label(RowPlacement::UnderHeader, &octo);
        assert_eq!(label, RowRepositoryLabel::Hidden);
        assert_eq!(label.text(&octo), None);
    }
}
