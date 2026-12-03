use qd_github::{BlobPermalink, LineSide, NewReviewThread, NewThreadSubject, ThreadLines};

use super::file_comment_links::FileCommentLinks;
use super::lines_label::lines_label;
use super::loaded_file::LoadedFile;
use super::patch_coverage::PatchCoverage;

/// Why lines beyond the patch take no GitHub comment yet: the link that
/// names them needs both commits in full.
pub const UNLINKABLE: &str = "GitHub's API takes line comments only on changed lines and their context, and a comment on the file needs the pull request's full commit ids to link these lines, which are not known yet.";

/// How a GitHub comment on lines of a file goes to GitHub, as their
/// [`PatchCoverage`] decides: a line conversation inside the patch; beyond
/// it, a comment on the file whose first line links the lines (GitHub's API
/// takes no line comment there), or, while the commits for that link are
/// not known in full, nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubPlacement {
    /// A conversation on the lines.
    LineThread,
    /// A comment on the file, its body led by this link to the lines.
    FileComment(BlobPermalink),
    /// Beyond the patch, with no link to write: it cannot be sent.
    Unlinkable,
}

impl GitHubPlacement {
    /// How a comment on lines `first..=last` on `side` of `loaded` goes to
    /// GitHub, links written against `links`.
    pub fn of(
        loaded: &LoadedFile,
        links: &FileCommentLinks,
        side: LineSide,
        first: u32,
        last: u32,
    ) -> Self {
        match PatchCoverage::of(loaded.file.patch.as_deref(), side, first, last) {
            PatchCoverage::InPatch => Self::LineThread,
            PatchCoverage::BeyondPatch => links
                .link_to(&loaded.file, side, first, last)
                .map_or(Self::Unlinkable, Self::FileComment),
        }
    }

    /// The conversation GitHub gets for a comment `body` on `lines` of
    /// `path`: on the lines, or on the file with the link on its own first
    /// line, a blank line, then `body`; or why it cannot be sent.
    pub fn thread(
        &self,
        path: &str,
        lines: ThreadLines,
        body: &str,
    ) -> Result<NewReviewThread, &'static str> {
        let (subject, body) = match self {
            Self::LineThread => (NewThreadSubject::Lines(lines), body.to_owned()),
            Self::FileComment(link) => (NewThreadSubject::File, link.comment_body(body)),
            Self::Unlinkable => return Err(UNLINKABLE),
        };
        Ok(NewReviewThread {
            path: path.to_owned(),
            subject,
            body,
        })
    }

    /// What the composer says before anything is typed, for a GitHub
    /// comment: nothing on lines GitHub takes; else how it goes and why.
    pub fn notice(&self, side: LineSide) -> Option<String> {
        match self {
            Self::LineThread => None,
            Self::FileComment(link) => {
                let start = (link.first() < link.last()).then_some(link.first());
                let lines = lines_label(side, link.last(), start);
                Some(format!(
                    "GitHub's API takes line comments only on changed lines and their context. This is sent as a comment on the file, with a link to {}{}.",
                    lines[..1].to_lowercase(),
                    &lines[1..]
                ))
            }
            Self::Unlinkable => Some(UNLINKABLE.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::{PullRequestFile, RepoRef};

    use super::*;

    const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";
    const BASE: &str = "b1d0952c9ed577acfe701ca70a8e2b66a248f67a";

    fn loaded() -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: "README.md".into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 1,
                deletions: 1,
                patch: Some("@@ -10,3 +10,3 @@\n a\n-b\n+B\n c".into()),
                sha: None,
            },
            DiffOptions::default(),
        )
    }

    fn links(head: &str) -> FileCommentLinks {
        FileCommentLinks::new(
            RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            Some(head.into()),
            Some(BASE.into()),
        )
    }

    fn lines(side: LineSide, line: u32, start_line: Option<u32>) -> ThreadLines {
        ThreadLines {
            side,
            line,
            start_line,
        }
    }

    /// Lines in the patch go as a line conversation with the body as typed.
    #[test]
    fn lines_in_the_patch_are_a_line_conversation() {
        let placement = GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::New, 10, 12);
        assert_eq!(placement, GitHubPlacement::LineThread);
        let thread = placement
            .thread("README.md", lines(LineSide::New, 12, Some(10)), "Why?")
            .unwrap();
        assert_eq!(
            thread.subject,
            NewThreadSubject::Lines(lines(LineSide::New, 12, Some(10)))
        );
        assert_eq!(thread.body, "Why?");
        assert_eq!(placement.notice(LineSide::New), None);
    }

    /// Lines beyond the patch go as a file comment whose body starts with
    /// the link to them, and the composer says so.
    #[test]
    fn lines_beyond_are_a_file_comment_linking_them() {
        let placement = GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::New, 100, 110);
        let thread = placement
            .thread("README.md", lines(LineSide::New, 110, Some(100)), "Why?")
            .unwrap();
        assert_eq!(thread.subject, NewThreadSubject::File);
        assert_eq!(
            thread.body,
            format!("https://github.com/octo/widgets/blob/{HEAD}/README.md#L100-L110\n\nWhy?")
        );
        assert_eq!(
            placement.notice(LineSide::New).as_deref(),
            Some(
                "GitHub's API takes line comments only on changed lines and their context. This is sent as a comment on the file, with a link to lines 100–110."
            )
        );
        let old = GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::Old, 98, 98);
        assert!(
            old.notice(LineSide::Old)
                .unwrap()
                .ends_with("with a link to line 98 (old).")
        );
        assert!(
            old.thread("README.md", lines(LineSide::Old, 98, None), "x")
                .unwrap()
                .body
                .starts_with(&format!(
                    "https://github.com/octo/widgets/blob/{BASE}/README.md#L98\n\n"
                ))
        );
    }

    /// Beyond the patch without the full head there is nothing to send, and
    /// the composer says why.
    #[test]
    fn beyond_without_full_commits_cannot_be_sent() {
        let placement = GitHubPlacement::of(&loaded(), &links("head"), LineSide::New, 100, 100);
        assert_eq!(placement, GitHubPlacement::Unlinkable);
        assert_eq!(
            placement.thread("README.md", lines(LineSide::New, 100, None), "x"),
            Err(UNLINKABLE)
        );
        assert_eq!(placement.notice(LineSide::New).as_deref(), Some(UNLINKABLE));
        assert_eq!(
            GitHubPlacement::of(&loaded(), &links("head"), LineSide::New, 11, 11),
            GitHubPlacement::LineThread
        );
    }
}
