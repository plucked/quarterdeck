use qd_github::{BlobPermalink, PullRequestFile, RepoRef, ReviewThread, ThreadSubjectType};

use super::file_comment_lines::{FileCommentLines, LinkedCommit};

/// What the links of file comments are written and read against: the pull
/// request's base repository and the shown head commit (a full id, as the
/// loaded files carry it, or `None` while unknown). A link always names
/// lines of the head: old-side numbers count from the merge base, which no
/// shown commit is, so old-side lines are linked by their new-side twins
/// (`HeadLines`). The base repository serves a fork's head commit too
/// (GitHub keeps every pull request's head in its base repository).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCommentLinks {
    repo: RepoRef,
    head_sha: Option<String>,
}

impl FileCommentLinks {
    /// Links in `repo` to the shown `head_sha`.
    pub fn new(repo: RepoRef, head_sha: Option<String>) -> Self {
        Self { repo, head_sha }
    }

    /// The link to new-side lines `first..=last` of `file`, at the shown
    /// head under the file's name. `None` while the head is not known as a
    /// full 40-character id.
    pub fn link_to(&self, file: &PullRequestFile, first: u32, last: u32) -> Option<BlobPermalink> {
        BlobPermalink::new(
            &self.repo,
            self.head_sha.as_deref()?,
            &file.filename,
            first,
            last,
        )
    }

    /// The lines a GitHub conversation on the whole file is about, when its
    /// first comment starts with a link in this repository to `thread.path`
    /// (or to `previous_name`, the file's name before a rename, for a commit
    /// other than the shown head): at the shown head under the file's name,
    /// lines of the new side; at any other commit (an earlier head, or a
    /// base), lines this revision may not have where it says. `None` for a
    /// conversation on lines (its own line says where it is) and for a file
    /// comment without such a link.
    pub fn lines_of(
        &self,
        thread: &ReviewThread,
        previous_name: Option<&str>,
    ) -> Option<FileCommentLines> {
        if thread.subject_type != ThreadSubjectType::File {
            return None;
        }
        let (link, _) = BlobPermalink::read_comment_body(&thread.comments.first()?.body)?;
        if !link.repo().is_same_as(&self.repo) {
            return None;
        }
        // The head has the file under its name; an older commit may have it
        // under the name before a rename.
        let is_current_name = link.path() == thread.path;
        let names_file = is_current_name || previous_name == Some(link.path());
        let is_head = self.head_sha.as_deref() == Some(link.commit());
        let commit = match (is_head, is_current_name, names_file) {
            (true, true, _) => LinkedCommit::ShownHead,
            (false, _, true) => LinkedCommit::Other,
            (true, false, _) | (false, _, false) => return None,
        };
        Some(FileCommentLines {
            first: link.first(),
            last: link.last(),
            commit,
        })
    }
}

#[cfg(test)]
mod tests {
    use qd_github::LineSide;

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

    fn links(head: &str) -> FileCommentLinks {
        FileCommentLinks::new(
            RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            Some(head.into()),
        )
    }

    /// The link names new-side lines at the head under the file's name,
    /// its path percent-encoded.
    #[test]
    fn links_the_head_under_the_files_name() {
        assert_eq!(
            links(HEAD).link_to(&renamed(), 3, 5).unwrap().url(),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/new%20name.rs#L3-L5")
        );
    }

    /// Without the full head there is no link.
    #[test]
    fn no_link_without_the_full_head() {
        assert!(links("head").link_to(&renamed(), 1, 1).is_none());
        assert!(links(&HEAD[..7]).link_to(&renamed(), 1, 1).is_none());
    }

    /// A file conversation on `path` whose first comment is `body`.
    fn file_thread(path: &str, body: &str) -> ReviewThread {
        ReviewThread {
            id: "T_file".into(),
            path: path.into(),
            subject_type: ThreadSubjectType::File,
            side: LineSide::New,
            line: Some(1),
            start_line: None,
            original_line: Some(1),
            is_resolved: false,
            is_outdated: false,
            permissions: qd_github::ThreadPermissions::default(),
            comments: vec![qd_github::ThreadComment {
                id: "C_1".into(),
                url: String::new(),
                author_login: "reviewer".into(),
                author_avatar_url: String::new(),
                body: body.into(),
                created_at: String::new(),
                is_pending: false,
                can_update: true,
                can_delete: true,
            }],
        }
    }

    /// Reads back what it writes: the head's lines on the new side. A link
    /// to any other commit (the base, an earlier head, under the file's
    /// name or its name before the rename) is read as lines of another
    /// commit, which are not anchored.
    #[test]
    fn reads_back_the_head_and_no_other_commit_as_shown() {
        let links = links(HEAD);
        let file = renamed();
        let read =
            |body: &str| links.lines_of(&file_thread("src/new name.rs", body), Some("src/old.rs"));
        let written = links.link_to(&file, 100, 110).unwrap().comment_body("Why?");
        assert_eq!(
            read(&written),
            Some(FileCommentLines {
                first: 100,
                last: 110,
                commit: LinkedCommit::ShownHead
            })
        );
        for (commit, path) in [
            (BASE, "src/old.rs"),
            (BASE, "src/new%20name.rs"),
            (
                "1111111111111111111111111111111111111111",
                "src/new%20name.rs",
            ),
        ] {
            let body =
                format!("https://github.com/octo/widgets/blob/{commit}/{path}#L7-L9\n\nWhy?");
            assert_eq!(
                read(&body),
                Some(FileCommentLines {
                    first: 7,
                    last: 9,
                    commit: LinkedCommit::Other
                }),
                "{commit} {path}"
            );
        }
    }

    /// No lines for a conversation on lines, a link to another file or
    /// repository, the head's lines under the old name, or a body that does
    /// not start with a link.
    #[test]
    fn reads_no_lines_from_anything_else() {
        let links = links(HEAD);
        let file = renamed();
        let body = links.link_to(&file, 3, 3).unwrap().comment_body("x");
        let mut on_lines = file_thread("src/new name.rs", &body);
        on_lines.subject_type = ThreadSubjectType::Line;
        assert_eq!(links.lines_of(&on_lines, None), None);
        assert_eq!(
            links.lines_of(&file_thread("src/other.rs", &body), None),
            None
        );
        let elsewhere = FileCommentLinks::new(
            RepoRef {
                owner: "someone".into(),
                name: "else".into(),
            },
            Some(HEAD.into()),
        );
        assert_eq!(
            elsewhere.lines_of(&file_thread("src/new name.rs", &body), None),
            None
        );
        let head_under_old_name =
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/old.rs#L3\n\nx");
        assert_eq!(
            links.lines_of(
                &file_thread("src/new name.rs", &head_under_old_name),
                Some("src/old.rs")
            ),
            None
        );
        assert_eq!(
            links.lines_of(&file_thread("src/new name.rs", "Plain words"), None),
            None
        );
        assert_eq!(
            links.lines_of(
                &file_thread("src/new name.rs", &format!("Look: {body}")),
                None
            ),
            None
        );
    }
}
