use qd_github::{BlobPermalink, LineSide, NewReviewThread, NewThreadSubject, ThreadLines};

use super::file_comment_links::FileCommentLinks;
use super::head_lines::HeadLines;
use super::lines_label::lines_label;
use super::loaded_file::LoadedFile;
use super::patch_coverage::PatchCoverage;

/// Why lines beyond the patch take no GitHub comment yet: the link that
/// names them needs both commits in full.
pub const UNLINKABLE: &str = "GitHub's API takes line comments only on changed lines and their context, and a comment on the file needs the pull request's full commit ids to link these lines, which are not known yet.";
/// Why old-side lines beyond the patch that end on a removed line take no
/// GitHub comment: the link names lines of the head, which has no such line.
pub const ENDS_ON_REMOVED_LINE: &str = "These lines reach beyond one changed block and end on a removed line, which GitHub's API cannot take. Comment on the removed lines and the rest separately, or keep this as a local note.";

/// How a GitHub comment on lines of a file goes to GitHub, as their
/// [`PatchCoverage`] decides: a line conversation inside the patch; beyond
/// it, a comment on the file whose first line links the lines at the shown
/// head (GitHub's API takes no line comment there; old-side lines linked by
/// their new-side twins, [`HeadLines`]), or nothing: while the head is not
/// known in full, or for old-side lines ending on a removed line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubPlacement {
    /// A conversation on the lines.
    LineThread,
    /// A comment on the file, its body led by this link to the lines.
    FileComment(BlobPermalink),
    /// Beyond the patch, with no link to write: it cannot be sent.
    Unlinkable,
    /// Old-side lines beyond the patch with an end on a removed line, which
    /// the head the link names does not have: it cannot be sent.
    EndsOnRemovedLine,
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
            PatchCoverage::BeyondPatch => match HeadLines::of(loaded, side, first, last) {
                HeadLines::At { first, last } => links
                    .link_to(&loaded.file, first, last)
                    .map_or(Self::Unlinkable, Self::FileComment),
                HeadLines::EndsOnRemovedLine => Self::EndsOnRemovedLine,
            },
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
            Self::EndsOnRemovedLine => return Err(ENDS_ON_REMOVED_LINE),
        };
        Ok(NewReviewThread {
            path: path.to_owned(),
            subject,
            body,
        })
    }

    /// What the composer says before anything is typed, for a GitHub
    /// comment: nothing on lines GitHub takes; else how it goes (naming the
    /// head lines the link names) and why, or why it cannot go.
    pub fn notice(&self) -> Option<String> {
        match self {
            Self::LineThread => None,
            Self::FileComment(link) => {
                let start = (link.first() < link.last()).then_some(link.first());
                let lines = lines_label(LineSide::New, link.last(), start);
                Some(format!(
                    "GitHub's API takes line comments only on changed lines and their context. This is sent as a comment on the file, with a link to {}{}.",
                    lines[..1].to_lowercase(),
                    &lines[1..]
                ))
            }
            Self::Unlinkable => Some(UNLINKABLE.to_owned()),
            Self::EndsOnRemovedLine => Some(ENDS_ON_REMOVED_LINE.to_owned()),
        }
    }

    /// Why a comment placed so cannot go to GitHub at all, as a draft or at
    /// once; `None` when it can, or may once the commits are known.
    pub fn refusal(&self) -> Option<&'static str> {
        match self {
            Self::LineThread | Self::FileComment(_) | Self::Unlinkable => None,
            Self::EndsOnRemovedLine => Some(ENDS_ON_REMOVED_LINE),
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::DiffOptions;
    use qd_github::{PullRequestFile, RepoRef};

    use super::*;

    const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";

    /// `README.md`, one hunk where two lines were added: old lines 10–12
    /// are new lines 10–14, so below it every old number is two less than
    /// the new one.
    fn loaded() -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: "README.md".into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 3,
                deletions: 1,
                patch: Some("@@ -10,3 +10,5 @@\n a\n-b\n+B\n+B2\n+B3\n c".into()),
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
        )
    }

    fn lines(side: LineSide, line: u32, start_line: Option<u32>) -> ThreadLines {
        ThreadLines {
            side,
            line,
            start_line,
        }
    }

    /// Lines in the patch go as a line conversation with the body as typed,
    /// the old side too.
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
        assert_eq!(placement.notice(), None);
        assert_eq!(placement.refusal(), None);
        assert_eq!(
            GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::Old, 11, 11),
            GitHubPlacement::LineThread
        );
    }

    /// Lines beyond the patch go as a file comment whose body starts with
    /// the link to them at the head, and the composer says so.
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
            placement.notice().as_deref(),
            Some(
                "GitHub's API takes line comments only on changed lines and their context. This is sent as a comment on the file, with a link to lines 100–110."
            )
        );
    }

    /// Old-side lines beyond the patch whose ends are unchanged link their
    /// new-side twins at the head, whose numbers differ below the change.
    #[test]
    fn old_lines_beyond_link_their_head_twins() {
        let placement = GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::Old, 10, 20);
        assert_eq!(
            placement
                .thread("README.md", lines(LineSide::Old, 20, Some(10)), "x")
                .unwrap()
                .body,
            format!("https://github.com/octo/widgets/blob/{HEAD}/README.md#L10-L22\n\nx")
        );
        assert!(
            placement
                .notice()
                .unwrap()
                .ends_with("with a link to lines 10–22.")
        );
    }

    /// Old-side lines beyond the patch ending on a removed line cannot go:
    /// the composer says why, and so does the refusal.
    #[test]
    fn old_lines_ending_on_a_removed_line_cannot_be_sent() {
        let placement = GitHubPlacement::of(&loaded(), &links(HEAD), LineSide::Old, 11, 20);
        assert_eq!(placement, GitHubPlacement::EndsOnRemovedLine);
        assert_eq!(
            placement.thread("README.md", lines(LineSide::Old, 20, Some(11)), "x"),
            Err(ENDS_ON_REMOVED_LINE)
        );
        assert_eq!(placement.notice().as_deref(), Some(ENDS_ON_REMOVED_LINE));
        assert_eq!(placement.refusal(), Some(ENDS_ON_REMOVED_LINE));
    }

    /// Beyond the patch without the full head there is nothing to send, and
    /// the composer says why; it is no refusal, since the head may arrive.
    #[test]
    fn beyond_without_full_commits_cannot_be_sent() {
        let placement = GitHubPlacement::of(&loaded(), &links("head"), LineSide::New, 100, 100);
        assert_eq!(placement, GitHubPlacement::Unlinkable);
        assert_eq!(
            placement.thread("README.md", lines(LineSide::New, 100, None), "x"),
            Err(UNLINKABLE)
        );
        assert_eq!(placement.notice().as_deref(), Some(UNLINKABLE));
        assert_eq!(placement.refusal(), None);
        assert_eq!(
            GitHubPlacement::of(&loaded(), &links("head"), LineSide::New, 11, 11),
            GitHubPlacement::LineThread
        );
    }
}
