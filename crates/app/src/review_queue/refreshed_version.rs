use qd_github::PullRequest;

/// What the running queue refresh did to the selected pull request's
/// version; a refresh starts at `Unchanged`, and so does a new selection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RefreshedVersion {
    /// The lists brought no newer `updated_at` for it (or it is in none):
    /// nothing has asked GitHub for its commits in this refresh.
    #[default]
    Unchanged,
    /// The lists brought a newer `updated_at`; showing it asks GitHub for its
    /// commits already.
    Newer,
}

impl RefreshedVersion {
    /// After the lists showed `refreshed` for the `selected` pull request: a
    /// different `updated_at` makes it `Newer`, and a refresh's later stage
    /// bringing the same one again keeps what an earlier stage found.
    pub fn after_listing(self, selected: Option<&PullRequest>, refreshed: &PullRequest) -> Self {
        let is_newer = selected.is_some_and(|selected| selected.updated_at != refreshed.updated_at);
        if is_newer { Self::Newer } else { self }
    }

    /// After the selection moved from pull request `previous` to `next` (by
    /// id): another pull request has had nothing asked for in this refresh.
    pub fn after_selecting(self, previous: Option<u64>, next: Option<u64>) -> Self {
        if previous == next {
            self
        } else {
            Self::Unchanged
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{RepoRef, User};

    use super::*;

    /// Pull request `id` at `updated_at`.
    fn pull_request(id: u64, updated_at: &str) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: String::new(),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: qd_github::PullRequestState::Open,
            created_at: String::new(),
            updated_at: updated_at.into(),
            branches: None,
            viewer_review: None,
            diff_stats: None,
            labels: Vec::new(),
            stack: None,
        }
    }

    /// A newer `updated_at` in the lists makes the version `Newer`; the same
    /// one, or nothing selected, leaves it `Unchanged`.
    #[test]
    fn a_newer_listing_marks_the_version_newer() {
        let shown = pull_request(1, "t1");
        assert_eq!(
            RefreshedVersion::Unchanged.after_listing(Some(&shown), &pull_request(1, "t2")),
            RefreshedVersion::Newer
        );
        assert_eq!(
            RefreshedVersion::Unchanged.after_listing(Some(&shown), &pull_request(1, "t1")),
            RefreshedVersion::Unchanged
        );
        assert_eq!(
            RefreshedVersion::Unchanged.after_listing(None, &pull_request(1, "t2")),
            RefreshedVersion::Unchanged
        );
    }

    /// The refresh's second stage listing the version the first one brought
    /// keeps it `Newer`, so the end of the refresh asks nothing twice.
    #[test]
    fn a_later_stage_keeps_newer() {
        let updated = pull_request(1, "t2");
        assert_eq!(
            RefreshedVersion::Newer.after_listing(Some(&updated), &updated),
            RefreshedVersion::Newer
        );
    }

    /// Selecting another pull request starts it over; the same one keeps it.
    #[test]
    fn another_selection_starts_over() {
        assert_eq!(
            RefreshedVersion::Newer.after_selecting(Some(1), Some(2)),
            RefreshedVersion::Unchanged
        );
        assert_eq!(
            RefreshedVersion::Newer.after_selecting(Some(1), None),
            RefreshedVersion::Unchanged
        );
        assert_eq!(
            RefreshedVersion::Newer.after_selecting(Some(1), Some(1)),
            RefreshedVersion::Newer
        );
    }
}
