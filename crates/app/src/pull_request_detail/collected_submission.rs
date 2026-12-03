use qd_cache::{NoteAnchor, NoteId, ReviewNote, ReviewSummary};
use qd_github::{NewThreadReply, ReviewSubmission, ThreadLines};

use super::file_comment_links::FileCommentLinks;
use super::github_placement::GitHubPlacement;
use super::loaded_file::LoadedFile;

/// A GitHub review to submit, with the ids of the notes its new
/// conversations and replies come from, in order, so each draft GitHub
/// takes can be dropped as it is taken.
#[derive(Debug)]
pub struct CollectedSubmission {
    pub submission: ReviewSubmission,
    pub thread_notes: Vec<NoteId>,
    pub reply_notes: Vec<NoteId>,
}

impl CollectedSubmission {
    /// The review of `drafts` (GitHub drafts of the shown revision) with
    /// the verdict and summary of `summary`, pinned to `head_sha`. Each
    /// draft on lines goes as [`GitHubPlacement`] decides from its file in
    /// `files` at this revision: a line conversation inside the patch, a
    /// comment on the file linking its lines (through `links`) beyond it; a
    /// draft whose file is not loaded goes on its lines as written. `Err`
    /// says why one cannot be sent (no full commits to link its lines), and
    /// nothing is sent then.
    pub fn collect(
        drafts: &[ReviewNote],
        summary: &ReviewSummary,
        head_sha: String,
        files: &[LoadedFile],
        links: &FileCommentLinks,
    ) -> Result<Self, &'static str> {
        let mut threads = Vec::new();
        let mut thread_notes = Vec::new();
        let mut replies = Vec::new();
        let mut reply_notes = Vec::new();
        for note in drafts {
            match &note.anchor {
                NoteAnchor::Line {
                    side,
                    line,
                    start_line,
                } => {
                    // Inside the patch on its lines; beyond it on the file, linking them.
                    let thread_lines = ThreadLines {
                        side: *side,
                        line: *line,
                        start_line: *start_line,
                    };
                    let placement = files
                        .iter()
                        .find(|loaded| loaded.filename() == note.path)
                        .map_or(GitHubPlacement::LineThread, |loaded| {
                            GitHubPlacement::of(
                                loaded,
                                links,
                                *side,
                                start_line.unwrap_or(*line),
                                *line,
                            )
                        });
                    threads.push(placement.thread(&note.path, thread_lines, &note.body)?);
                    thread_notes.push(note.id);
                }
                NoteAnchor::Reply { thread_id } => {
                    replies.push(NewThreadReply {
                        thread_id: thread_id.clone(),
                        body: note.body.clone(),
                    });
                    reply_notes.push(note.id);
                }
            }
        }
        Ok(Self {
            submission: ReviewSubmission {
                head_sha,
                event: summary.event,
                body: summary.body.trim().to_owned(),
                threads,
                replies,
            },
            thread_notes,
            reply_notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use qd_cache::{NoteDestination, ReviewScope};
    use qd_diff::DiffOptions;
    use qd_github::{LineSide, NewThreadSubject, PullRequestFile, RepoRef, ReviewEvent};

    use super::*;
    use crate::pull_request_detail::github_placement::UNLINKABLE;

    const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";
    const BASE: &str = "b1d0952c9ed577acfe701ca70a8e2b66a248f67a";

    /// `a.rs`, changed at new line 11 (its hunk: lines 10–12 on both sides).
    fn files() -> Vec<LoadedFile> {
        vec![LoadedFile::build(
            PullRequestFile {
                filename: "a.rs".into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 1,
                deletions: 1,
                patch: Some("@@ -10,3 +10,3 @@\n a\n-b\n+B\n c".into()),
                sha: None,
            },
            DiffOptions::default(),
        )]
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

    /// A GitHub draft on `path` with `anchor` and `body`.
    fn draft(path: &str, anchor: NoteAnchor, body: &str) -> ReviewNote {
        ReviewNote {
            id: NoteId::generate(),
            destination: NoteDestination::GitHub,
            scope: ReviewScope::PullRequest(1),
            path: path.into(),
            head_sha: Some(HEAD.into()),
            base_sha: Some(BASE.into()),
            excerpt: None,
            anchor,
            body: body.into(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn on_lines(side: LineSide, line: u32, start_line: Option<u32>) -> NoteAnchor {
        NoteAnchor::Line {
            side,
            line,
            start_line,
        }
    }

    /// Drafts in the patch stay line conversations; drafts beyond it (one
    /// line, a range across the hunk's edge, the old side) become comments
    /// on the file led by the link to their lines; replies stay replies;
    /// every note keeps its index.
    #[test]
    fn drafts_beyond_the_patch_become_file_comments() {
        let drafts = vec![
            draft(
                "a.rs",
                on_lines(LineSide::New, 12, Some(10)),
                "In the patch",
            ),
            draft("a.rs", on_lines(LineSide::New, 40, None), "Far below"),
            draft(
                "a.rs",
                on_lines(LineSide::New, 13, Some(11)),
                "Across the edge",
            ),
            draft("a.rs", on_lines(LineSide::Old, 3, None), "Old far above"),
            draft(
                "other.rs",
                on_lines(LineSide::New, 5, None),
                "File not loaded",
            ),
            draft(
                "a.rs",
                NoteAnchor::Reply {
                    thread_id: "T_1".into(),
                },
                "Agreed",
            ),
        ];
        let summary = ReviewSummary {
            event: ReviewEvent::Approve,
            body: " Ship it \n".into(),
        };
        let collected =
            CollectedSubmission::collect(&drafts, &summary, HEAD.into(), &files(), &links(HEAD))
                .unwrap();
        let threads: Vec<_> = collected
            .submission
            .threads
            .iter()
            .map(|thread| (thread.subject, thread.body.as_str()))
            .collect();
        let link = |commit: &str, lines: &str| {
            format!("https://github.com/octo/widgets/blob/{commit}/a.rs#{lines}\n\n")
        };
        assert_eq!(
            threads,
            [
                (
                    NewThreadSubject::Lines(ThreadLines {
                        side: LineSide::New,
                        line: 12,
                        start_line: Some(10)
                    }),
                    "In the patch"
                ),
                (
                    NewThreadSubject::File,
                    format!("{}Far below", link(HEAD, "L40")).as_str()
                ),
                (
                    NewThreadSubject::File,
                    format!("{}Across the edge", link(HEAD, "L11-L13")).as_str()
                ),
                (
                    NewThreadSubject::File,
                    format!("{}Old far above", link(BASE, "L3")).as_str()
                ),
                (
                    NewThreadSubject::Lines(ThreadLines {
                        side: LineSide::New,
                        line: 5,
                        start_line: None
                    }),
                    "File not loaded"
                ),
            ]
        );
        let ids: Vec<_> = drafts.iter().map(|note| note.id).collect();
        assert_eq!(collected.thread_notes, ids[..5]);
        assert_eq!(collected.reply_notes, ids[5..]);
        assert_eq!(collected.submission.replies[0].thread_id, "T_1");
        assert_eq!(collected.submission.body, "Ship it");
        assert_eq!(collected.submission.event, ReviewEvent::Approve);
    }

    /// A draft beyond the patch without the full commits to link its lines
    /// stops the whole submission, saying why.
    #[test]
    fn a_draft_that_cannot_be_linked_stops_the_submission() {
        let drafts = vec![
            draft("a.rs", on_lines(LineSide::New, 11, None), "In the patch"),
            draft("a.rs", on_lines(LineSide::New, 40, None), "Far below"),
        ];
        let collected = CollectedSubmission::collect(
            &drafts,
            &ReviewSummary::default(),
            "head".into(),
            &files(),
            &links("head"),
        );
        assert_eq!(collected.err(), Some(UNLINKABLE));
    }
}
