use qd_github::{PullRequestReference, RepoRef};

/// How many "Open …" rows a bare number offers at most (one per known repository).
const MAX_OPEN_TARGETS: usize = 5;

/// A pull request the search offers to open from GitHub: an "Open
/// owner/name#123" row, because no tab shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTarget {
    pub repo: RepoRef,
    pub number: u64,
}

impl OpenTarget {
    /// Whether `other` is the same pull request (the repository's case aside).
    pub fn is_same_as(&self, other: &OpenTarget) -> bool {
        self.number == other.number && self.repo.is_same_as(&other.repo)
    }

    /// `owner/name#123`, as the row and the status line name it.
    pub fn label(&self) -> String {
        format!("{}#{}", self.repo.full_name(), self.number)
    }

    /// The rows a search for `reference` offers: a reference naming its
    /// repository gives that one; a bare number one per repository of
    /// `known_repositories` (in their order: the shown tab's first), at most
    /// five. A pull request some tab shows already (`is_shown`) gets none:
    /// the search finds it there.
    pub fn for_reference(
        reference: &PullRequestReference,
        known_repositories: &[&RepoRef],
        is_shown: impl Fn(&RepoRef, u64) -> bool,
    ) -> Vec<Self> {
        let candidates: Vec<Self> = match reference {
            PullRequestReference::InRepository { repo, number } => vec![Self {
                repo: repo.clone(),
                number: *number,
            }],
            PullRequestReference::Number(number) => known_repositories
                .iter()
                .map(|repo| Self {
                    repo: (*repo).clone(),
                    number: *number,
                })
                .collect(),
        };
        candidates
            .into_iter()
            .filter(|target| !is_shown(&target.repo, target.number))
            .take(MAX_OPEN_TARGETS)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> RepoRef {
        RepoRef {
            owner: "octo".into(),
            name: name.into(),
        }
    }

    fn labels(targets: &[OpenTarget]) -> Vec<String> {
        targets.iter().map(OpenTarget::label).collect()
    }

    /// A reference naming its repository offers that pull request alone,
    /// whatever repositories are known.
    #[test]
    fn repository_reference_offers_one_row() {
        let reference = PullRequestReference::InRepository {
            repo: repo("gears"),
            number: 12,
        };
        let known = [&repo("widgets")];
        let targets = OpenTarget::for_reference(&reference, &known, |_, _| false);
        assert_eq!(labels(&targets), ["octo/gears#12"]);
    }

    /// A bare number offers one row per known repository, in their order,
    /// at most five.
    #[test]
    fn bare_number_offers_each_known_repository_capped() {
        let known: Vec<RepoRef> = ["a", "b", "c", "d", "e", "f"]
            .into_iter()
            .map(repo)
            .collect();
        let known: Vec<&RepoRef> = known.iter().collect();
        let targets =
            OpenTarget::for_reference(&PullRequestReference::Number(7), &known, |_, _| false);
        assert_eq!(
            labels(&targets),
            ["octo/a#7", "octo/b#7", "octo/c#7", "octo/d#7", "octo/e#7"]
        );
    }

    /// A pull request a tab shows already gets no row; the others stay.
    #[test]
    fn shown_pull_requests_get_no_row() {
        let known = [&repo("widgets"), &repo("gears")];
        let is_shown = |repo: &RepoRef, number: u64| repo.name == "widgets" && number == 7;
        let targets = OpenTarget::for_reference(&PullRequestReference::Number(7), &known, is_shown);
        assert_eq!(labels(&targets), ["octo/gears#7"]);
        let reference = PullRequestReference::InRepository {
            repo: repo("widgets"),
            number: 7,
        };
        assert_eq!(
            OpenTarget::for_reference(&reference, &known, is_shown),
            Vec::<OpenTarget>::new()
        );
    }
}
