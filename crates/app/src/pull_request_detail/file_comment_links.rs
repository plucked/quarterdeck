use qd_github::{
    BlobPermalink, LineSide, PullRequestFile, RepoRef, ReviewThread, ThreadSubjectType,
};

use super::file_comment_lines::{FileCommentLines, LinkedCommit};

/// What the links of file comments are written and read against: the pull
/// request's base repository and the shown head and base commits (full ids,
/// as the loaded files carry them, or `None` while unknown).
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

    /// The lines a GitHub conversation on the whole file is about, when its
    /// first comment starts with a link written by [`Self::link_to`] (any
    /// commit) to this repository's `thread.path`, or, at the shown base,
    /// to `previous_name`, the file's name before a rename. `None` for a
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
        // The head has the file under its name; the base, and an older
        // commit, under the name before a rename or the same name.
        let is_current_name = link.path() == thread.path;
        let names_file = is_current_name || previous_name == Some(link.path());
        let is_head = self.head_sha.as_deref() == Some(link.commit());
        let is_base = self.base_sha.as_deref() == Some(link.commit());
        let commit = match (is_head, is_base) {
            (true, _) if is_current_name => LinkedCommit::ShownHead,
            (false, true) if names_file => LinkedCommit::ShownBase,
            (false, false) if names_file => LinkedCommit::Other,
            (true | false, _) => return None,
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

    /// Reads back what it writes: the head's lines on the new side, the
    /// base's under the old name on the old side, another commit's as
    /// lines of no shown side.
    #[test]
    fn reads_back_the_lines_it_links() {
        let links = links(HEAD, BASE);
        let file = renamed();
        let body = |side, first, last| {
            links
                .link_to(&file, side, first, last)
                .unwrap()
                .comment_body("Why?")
        };
        let read =
            |body: &str| links.lines_of(&file_thread("src/new name.rs", body), Some("src/old.rs"));
        assert_eq!(
            read(&body(LineSide::New, 100, 110)),
            Some(FileCommentLines {
                first: 100,
                last: 110,
                commit: LinkedCommit::ShownHead
            })
        );
        assert_eq!(
            read(&body(LineSide::Old, 98, 98)),
            Some(FileCommentLines {
                first: 98,
                last: 98,
                commit: LinkedCommit::ShownBase
            })
        );
        let older = links_to_other_commit()
            .link_to(&file, LineSide::New, 7, 9)
            .unwrap();
        assert_eq!(
            read(&older.comment_body("Why?")),
            Some(FileCommentLines {
                first: 7,
                last: 9,
                commit: LinkedCommit::Other
            })
        );
    }

    /// No lines for a conversation on lines, a link to another file or
    /// repository, the head's lines under the old name, or a body that does
    /// not start with a link.
    #[test]
    fn reads_no_lines_from_anything_else() {
        let links = links(HEAD, BASE);
        let file = renamed();
        let body = links
            .link_to(&file, LineSide::New, 3, 3)
            .unwrap()
            .comment_body("x");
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
            Some(BASE.into()),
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

    /// Links in the same repository to a commit that is neither shown one.
    fn links_to_other_commit() -> FileCommentLinks {
        links("1111111111111111111111111111111111111111", BASE)
    }
}
