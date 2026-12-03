use qd_github::{BlobPermalink, LineSide, PullRequestFile, RepoRef};

/// What the links of file comments are written against: the pull request's
/// base repository and the shown head and base commits (full ids, as the
/// loaded files carry them, or `None` while unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCommentLinks {
    repo: RepoRef,
    head_sha: Option<String>,
    base_sha: Option<String>,
}

impl FileCommentLinks {
    /// Links in `repo` to the shown `head_sha` and `base_sha`.
    pub fn new(repo: RepoRef, head_sha: Option<String>, base_sha: Option<String>) -> Self {
        Self {
            repo,
            head_sha,
            base_sha,
        }
    }

    /// The link to lines `first..=last` on `side` of `file`: the new side at
    /// the shown head under the file's name, the old side at the shown base
    /// under its previous name when it was renamed. `None` when that commit
    /// is not known as a full 40-character id.
    pub fn link_to(
        &self,
        file: &PullRequestFile,
        side: LineSide,
        first: u32,
        last: u32,
    ) -> Option<BlobPermalink> {
        let (commit, path) = match side {
            LineSide::New => (self.head_sha.as_deref()?, file.filename.as_str()),
            LineSide::Old => (
                self.base_sha.as_deref()?,
                file.previous_filename
                    .as_deref()
                    .unwrap_or(file.filename.as_str()),
            ),
        };
        BlobPermalink::new(&self.repo, commit, path, first, last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";
    const BASE: &str = "b1d0952c9ed577acfe701ca70a8e2b66a248f67a";

    fn renamed() -> PullRequestFile {
        PullRequestFile {
            filename: "src/new name.rs".into(),
            previous_filename: Some("src/old.rs".into()),
            status: "renamed".into(),
            additions: 1,
            deletions: 1,
            patch: None,
            sha: None,
        }
    }

    fn links(head: &str, base: &str) -> FileCommentLinks {
        FileCommentLinks::new(
            RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            Some(head.into()),
            Some(base.into()),
        )
    }

    /// The new side links the head under the file's name, the old side the
    /// base under its name before the rename.
    #[test]
    fn links_each_side_to_its_commit_and_name() {
        let links = links(HEAD, BASE);
        assert_eq!(
            links
                .link_to(&renamed(), LineSide::New, 3, 5)
                .unwrap()
                .url(),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/new%20name.rs#L3-L5")
        );
        assert_eq!(
            links
                .link_to(&renamed(), LineSide::Old, 9, 9)
                .unwrap()
                .url(),
            format!("https://github.com/octo/widgets/blob/{BASE}/src/old.rs#L9")
        );
    }

    /// Without a full commit id there is no link.
    #[test]
    fn no_link_without_full_commits() {
        assert!(
            links("head", BASE)
                .link_to(&renamed(), LineSide::New, 1, 1)
                .is_none()
        );
        assert!(
            links(HEAD, &BASE[..7])
                .link_to(&renamed(), LineSide::Old, 1, 1)
                .is_none()
        );
        assert!(
            links(HEAD, BASE)
                .link_to(&renamed(), LineSide::Old, 1, 1)
                .is_some()
        );
    }
}
