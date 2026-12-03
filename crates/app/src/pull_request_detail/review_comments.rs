use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::SharedString;
use qd_cache::{NoteAnchor, NoteDestination, NoteId, ReviewNote, ReviewSummary};
use qd_github::{
    BlobPermalink, LineSide, PullRequestReviewState, ReviewEvent, ReviewThread, ThreadComment,
    ThreadSubjectType,
};
use qd_markdown::{MarkdownDocument, SingleNewline};

use super::comment_card::CommentCard;
use super::comment_scope::CommentScope;
use super::file_comment_lines::{FileCommentLines, LinkedCommit};
use super::file_comment_links::FileCommentLinks;
use super::loaded_file::LoadedFile;
use super::patch_coverage::PatchCoverage;
use super::placed_card::PlacedCard;

/// The review comments of the shown files: GitHub's conversations (a single
/// pull request only), the user's notes (local ones and GitHub drafts) and
/// the GitHub review's summary, with every body parsed once for display.
#[derive(Default)]
pub struct ReviewComments {
    pub github: Option<PullRequestReviewState>,
    /// Why GitHub's conversations could not be read.
    pub github_error: Option<SharedString>,
    pub is_loading_github: bool,
    /// The user's notes of the shown scope, both destinations.
    pub notes: Vec<ReviewNote>,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub summary: ReviewSummary,
    /// Parsed bodies by comment key (a GitHub node id, or `note-<id>`), with
    /// the text they were parsed from.
    documents: HashMap<String, (String, Arc<MarkdownDocument>)>,
    /// The lines each GitHub conversation on a whole file is about, by
    /// thread id, read back from the link leading its first comment
    /// (`refresh_file_comments`); file conversations without one are absent.
    file_comments: HashMap<String, FileCommentLines>,
    /// The file conversations whose card leaves the link line out of the
    /// shown body: a link to the shown head whose lines the diff shows or
    /// can reveal, so the card sits at them or Show in file takes it there.
    /// Any other link stays in the body, as the only way to see its lines.
    hidden_links: HashSet<String>,
}

impl ReviewComments {
    /// The cards to show in `scope`: GitHub's conversations and drafts (on
    /// a single pull request) and the local notes.
    pub fn cards(&self, scope: CommentScope) -> Vec<PlacedCard> {
        let mut cards = Vec::new();

        // GitHub's conversations, each with the drafts replying to it.
        if scope.includes(NoteDestination::GitHub)
            && let Some(state) = &self.github
        {
            for (index, thread) in state.threads.iter().enumerate() {
                let replies = self
                    .notes
                    .iter()
                    .filter(|note| {
                        note.destination == NoteDestination::GitHub
                            && matches!(&note.anchor, NoteAnchor::Reply { thread_id } if *thread_id == thread.id)
                    })
                    .map(|note| note.id)
                    .collect();
                let (anchor, start_line) = self.thread_place(thread);
                cards.push(PlacedCard {
                    card: CommentCard::Thread {
                        thread: index,
                        replies,
                    },
                    path: thread.path.clone(),
                    anchor,
                    start_line,
                });
            }
        }

        // The user's notes on lines: GitHub drafts only where GitHub conversations show.
        for note in self
            .notes
            .iter()
            .filter(|note| scope.includes(note.destination))
        {
            if let NoteAnchor::Line {
                side,
                line,
                start_line,
            } = &note.anchor
            {
                cards.push(PlacedCard {
                    card: CommentCard::Note(note.id),
                    path: note.path.clone(),
                    anchor: note
                        .matches_revision(self.head_sha.as_deref(), self.base_sha.as_deref())
                        .then_some((*side, *line)),
                    start_line: *start_line,
                });
            }
        }
        cards
    }

    /// The lines GitHub conversation `thread_id` on a whole file is about,
    /// when its first comment links them.
    pub fn file_comment_lines(&self, thread_id: &str) -> Option<FileCommentLines> {
        self.file_comments.get(thread_id).copied()
    }

    /// Reads again which lines each GitHub conversation on a whole file is
    /// about, from the link leading its first comment, against `links` (the
    /// shown repository and commits) and the previous names of `files`.
    pub fn refresh_file_comments(
        &mut self,
        links: Option<&FileCommentLinks>,
        files: &[LoadedFile],
    ) {
        let threads = self.github.as_ref().map_or(&[][..], |state| &state.threads);
        self.file_comments.clear();
        self.hidden_links.clear();
        let Some(links) = links else {
            return;
        };
        // Only conversations on a whole file link lines; their files are
        // looked up by name, the map built once.
        let mut file_threads = threads
            .iter()
            .filter(|thread| thread.subject_type == ThreadSubjectType::File)
            .peekable();
        if file_threads.peek().is_none() {
            return;
        }
        let files_by_name: HashMap<&str, &LoadedFile> = files
            .iter()
            .map(|loaded| (loaded.filename(), loaded))
            .collect();
        for thread in file_threads {
            let loaded = files_by_name.get(thread.path.as_str()).copied();
            let previous_name = loaded.and_then(|loaded| loaded.file.previous_filename.as_deref());
            let Some(linked) = links.lines_of(thread, previous_name) else {
                continue;
            };
            // The link line goes only where the card can stand at its lines.
            let can_stand_at_lines = match linked.commit {
                LinkedCommit::ShownHead => {
                    loaded.is_some_and(|loaded| loaded.has_new_line(linked.last))
                }
                LinkedCommit::Other => false,
            };
            if can_stand_at_lines {
                self.hidden_links.insert(thread.id.clone());
            }
            self.file_comments.insert(thread.id.clone(), linked);
        }
    }

    /// Where a GitHub conversation's card sits, and the first line of its
    /// span: under its line on its side (none when outdated: its line is
    /// gone); a conversation on the whole file under the lines its link
    /// names at a shown commit, else under the file header, never at its
    /// `line` 1, which is GitHub's placeholder, not a line.
    fn thread_place(&self, thread: &ReviewThread) -> (Option<(LineSide, u32)>, Option<u32>) {
        match thread.subject_type {
            ThreadSubjectType::Line => (
                thread.line.map(|line| (thread.side, line)),
                thread.start_line,
            ),
            ThreadSubjectType::File => {
                self.file_comments
                    .get(&thread.id)
                    .map_or((None, None), |lines| {
                        let anchor = lines.anchor();
                        (anchor, anchor.and(lines.start_line()))
                    })
            }
        }
    }

    /// The GitHub drafts of the shown revision on lines beyond the patch of
    /// their file in `files` ([`PatchCoverage::BeyondPatch`]): they go to
    /// GitHub as comments on the file, linking their lines. Outdated drafts
    /// and drafts of files not loaded are left out.
    pub fn file_comment_drafts(&self, files: &[LoadedFile]) -> HashSet<NoteId> {
        self.notes_to(NoteDestination::GitHub)
            .filter(|note| {
                note.matches_revision(self.head_sha.as_deref(), self.base_sha.as_deref())
            })
            .filter_map(|note| {
                let NoteAnchor::Line {
                    side,
                    line,
                    start_line,
                } = &note.anchor
                else {
                    return None;
                };
                let loaded = files.iter().find(|loaded| loaded.filename() == note.path)?;
                let coverage = PatchCoverage::of(
                    loaded.file.patch.as_deref(),
                    *side,
                    start_line.unwrap_or(*line),
                    *line,
                );
                (coverage == PatchCoverage::BeyondPatch).then_some(note.id)
            })
            .collect()
    }

    /// Whether the GitHub review can be submitted: it has drafts, a pending
    /// review begun in the browser, a verdict other than a comment, or a
    /// summary.
    pub fn can_submit(&self) -> bool {
        let has_pending = self
            .github
            .as_ref()
            .is_some_and(|state| state.pending_review_id.is_some());
        self.notes_to(NoteDestination::GitHub).next().is_some()
            || has_pending
            || self.summary.event != ReviewEvent::Comment
            || !self.summary.body.trim().is_empty()
    }

    pub fn note(&self, id: NoteId) -> Option<&ReviewNote> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// The notes going to `destination`.
    pub fn notes_to(&self, destination: NoteDestination) -> impl Iterator<Item = &ReviewNote> {
        self.notes
            .iter()
            .filter(move |note| note.destination == destination)
    }

    /// Parses every comment body not parsed yet (or changed since), and
    /// forgets the documents of comments that are gone. The link leading a
    /// file comment's first comment, and the blank line after it, are left
    /// out where the card stands at the head lines it names (`hidden_links`):
    /// the card names the lines instead.
    pub fn refresh_documents(&mut self) {
        let mut bodies: Vec<(String, &str)> = self
            .notes
            .iter()
            .map(|note| (note_key(note.id), note.body.as_str()))
            .collect();
        if let Some(state) = &self.github {
            for thread in &state.threads {
                let hides_link = self.hidden_links.contains(&thread.id);
                for (index, comment) in thread.comments.iter().enumerate() {
                    bodies.push((
                        comment.id.clone(),
                        shown_body(comment, hides_link && index == 0),
                    ));
                }
            }
        }
        let mut documents = HashMap::new();
        for (key, body) in bodies {
            let document = match self.documents.remove(&key) {
                Some((parsed_body, document)) if parsed_body == body => document,
                // GitHub shows its comments with each newline a line break; local notes are
                // written in the same editor and read the same way.
                Some(_) | None => Arc::new(MarkdownDocument::parse(body, SingleNewline::LineBreak)),
            };
            documents.insert(key, (body.to_owned(), document));
        }
        self.documents = documents;
    }

    /// The parsed body of the comment with `key`.
    pub fn document(&self, key: &str) -> Option<Arc<MarkdownDocument>> {
        self.documents
            .get(key)
            .map(|(_, document)| document.clone())
    }
}

/// What of `comment`'s body shows: all of it, or, for the first comment of
/// a file comment whose card stands at the lines its link names
/// (`hides_link`), the text after the link and the blank line.
fn shown_body(comment: &ThreadComment, hides_link: bool) -> &str {
    if hides_link && let Some((_, text)) = BlobPermalink::read_comment_body(&comment.body) {
        return text;
    }
    &comment.body
}

/// The document key of a note.
pub fn note_key(id: NoteId) -> String {
    format!("note-{id:?}")
}

#[cfg(test)]
mod tests {
    use qd_github::{ThreadComment, ThreadPermissions};

    use super::*;

    /// A conversation of `subject_type` on line `line` of the new side of `a.rs`.
    fn thread(id: &str, subject_type: ThreadSubjectType, line: Option<u32>) -> ReviewThread {
        ReviewThread {
            id: id.into(),
            path: "a.rs".into(),
            subject_type,
            side: LineSide::New,
            line,
            start_line: None,
            original_line: line,
            is_resolved: false,
            is_outdated: false,
            permissions: ThreadPermissions::default(),
            comments: Vec::<ThreadComment>::new(),
        }
    }

    /// A file conversation reads back at GitHub's placeholder line 1; it is
    /// never anchored there, so it shows under the file header, while a
    /// line conversation on line 1 stays under that line.
    #[test]
    fn file_conversations_are_not_anchored_at_line_one() {
        let comments = ReviewComments {
            github: Some(PullRequestReviewState {
                pull_request_node_id: "PR".into(),
                viewer_login: "reader".into(),
                viewer_is_author: false,
                pending_review_id: None,
                pending_review_commit: None,
                threads: vec![
                    thread("T_file", ThreadSubjectType::File, Some(1)),
                    thread("T_line", ThreadSubjectType::Line, Some(1)),
                ],
            }),
            ..ReviewComments::default()
        };
        let anchors: Vec<_> = comments
            .cards(CommentScope::GitHubAndLocal)
            .into_iter()
            .map(|card| card.anchor)
            .collect();
        assert_eq!(anchors, [None, Some((LineSide::New, 1))]);
    }

    /// Only GitHub drafts of the shown revision beyond their file's patch
    /// go as file comments: not drafts in the patch, local notes, outdated
    /// drafts or drafts of files not loaded.
    #[test]
    fn file_comment_drafts_are_github_drafts_beyond_the_patch() {
        use qd_cache::ReviewScope;
        use qd_diff::DiffOptions;
        use qd_github::PullRequestFile;

        let files = [LoadedFile::build(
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
        )];
        let note = |destination, path: &str, line, head: &str| ReviewNote {
            id: NoteId::generate(),
            destination,
            scope: ReviewScope::PullRequest(1),
            path: path.into(),
            head_sha: Some(head.into()),
            base_sha: Some("base".into()),
            excerpt: None,
            anchor: NoteAnchor::Line {
                side: LineSide::New,
                line,
                start_line: None,
            },
            body: String::new(),
            created_at: 0,
            updated_at: 0,
        };
        let comments = ReviewComments {
            notes: vec![
                note(NoteDestination::GitHub, "a.rs", 40, "head"),
                note(NoteDestination::GitHub, "a.rs", 11, "head"),
                note(NoteDestination::Local, "a.rs", 40, "head"),
                note(NoteDestination::GitHub, "a.rs", 40, "older"),
                note(NoteDestination::GitHub, "b.rs", 40, "head"),
            ],
            head_sha: Some("head".into()),
            base_sha: Some("base".into()),
            ..ReviewComments::default()
        };
        assert_eq!(
            comments.file_comment_drafts(&files),
            HashSet::from([comments.notes[0].id])
        );
    }

    /// A file conversation on `path` whose first comment is `body`.
    fn file_thread(id: &str, path: &str, body: &str) -> ReviewThread {
        let mut thread = thread(id, ThreadSubjectType::File, Some(1));
        thread.path = path.into();
        thread.comments = vec![ThreadComment {
            id: format!("C_{id}"),
            url: String::new(),
            author_login: "reviewer".into(),
            author_avatar_url: String::new(),
            body: body.into(),
            created_at: String::new(),
            is_pending: false,
            can_update: true,
            can_delete: true,
        }];
        thread
    }

    /// File comments read back: one linking the head's lines sits under the
    /// last of them on the new side, the link line gone from its shown body
    /// (the stored body keeps it); one linking any other commit (the base
    /// under the name before a rename, an earlier head) under the file
    /// header, labelled as another commit's lines, its link shown; one
    /// linking head lines of a file not loaded keeps its link too; a body
    /// without a link shows whole.
    #[test]
    fn file_comments_sit_under_the_lines_they_link() {
        use qd_diff::DiffOptions;
        use qd_github::{PullRequestFile, RepoRef};

        const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";
        const BASE: &str = "b1d0952c9ed577acfe701ca70a8e2b66a248f67a";
        const OTHER: &str = "1111111111111111111111111111111111111111";
        let files = [LoadedFile::build(
            PullRequestFile {
                filename: "src/new.rs".into(),
                previous_filename: Some("src/old.rs".into()),
                status: "renamed".into(),
                additions: 1,
                deletions: 1,
                patch: Some("@@ -1 +1 @@\n-a\n+b".into()),
                sha: None,
            },
            DiffOptions::default(),
        )];
        let link = |commit: &str, path: &str, lines: &str| {
            format!("https://github.com/octo/widgets/blob/{commit}/{path}#{lines}\n\nWhy?")
        };
        let mut comments = ReviewComments {
            github: Some(PullRequestReviewState {
                pull_request_node_id: "PR".into(),
                viewer_login: "reader".into(),
                viewer_is_author: false,
                pending_review_id: None,
                pending_review_commit: None,
                threads: vec![
                    file_thread("head", "src/new.rs", &link(HEAD, "src/new.rs", "L100-L110")),
                    file_thread("base", "src/new.rs", &link(BASE, "src/old.rs", "L98")),
                    file_thread("other", "src/new.rs", &link(OTHER, "src/new.rs", "L7-L9")),
                    file_thread("plain", "src/new.rs", "About the whole file."),
                    file_thread("unloaded", "src/gone.rs", &link(HEAD, "src/gone.rs", "L3")),
                ],
            }),
            ..ReviewComments::default()
        };
        let links = FileCommentLinks::new(
            RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            Some(HEAD.into()),
        );
        comments.refresh_file_comments(Some(&links), &files);
        comments.refresh_documents();
        let places: Vec<_> = comments
            .cards(CommentScope::GitHubAndLocal)
            .into_iter()
            .map(|card| (card.anchor, card.start_line))
            .collect();
        assert_eq!(
            places,
            [
                (Some((LineSide::New, 110)), Some(100)),
                (None, None),
                (None, None),
                (None, None),
                (Some((LineSide::New, 3)), None),
            ]
        );
        assert_eq!(
            comments
                .file_comment_lines("other")
                .map(FileCommentLines::label),
            Some("Lines 7–9 at another commit".to_owned())
        );
        assert_eq!(comments.file_comment_lines("plain"), None);
        let shown = |id: &str| comments.documents.get(id).map(|(body, _)| body.clone());
        assert_eq!(shown("C_head").as_deref(), Some("Why?"));
        assert_eq!(shown("C_plain").as_deref(), Some("About the whole file."));
        // A link to another commit, or to head lines no loaded file can show, stays in the body.
        for (id, link) in [
            ("C_base", link(BASE, "src/old.rs", "L98")),
            ("C_other", link(OTHER, "src/new.rs", "L7-L9")),
            ("C_unloaded", link(HEAD, "src/gone.rs", "L3")),
        ] {
            assert_eq!(shown(id), Some(link), "{id}");
        }
        let stored = &comments.github.as_ref().unwrap().threads[0].comments[0].body;
        assert!(stored.starts_with("https://github.com/octo/widgets/blob/"));

        // Without the shown commits known, no link is read: all under the header.
        comments.refresh_file_comments(None, &files);
        assert!(
            comments
                .cards(CommentScope::GitHubAndLocal)
                .iter()
                .all(|card| card.anchor.is_none())
        );
    }

    /// GitHub comments and local notes render as GitHub shows comments: each single newline
    /// is a line break, in a paragraph and in a quote.
    #[test]
    fn comment_bodies_keep_their_line_breaks() {
        use qd_cache::ReviewScope;
        use qd_markdown::MarkdownBlock;

        let mut comments = ReviewComments {
            notes: vec![ReviewNote {
                id: NoteId::generate(),
                destination: NoteDestination::Local,
                scope: ReviewScope::PullRequest(1),
                path: "a.rs".into(),
                head_sha: None,
                base_sha: None,
                excerpt: None,
                anchor: NoteAnchor::Line {
                    side: LineSide::New,
                    line: 1,
                    start_line: None,
                },
                body: "> a\n> b".into(),
                created_at: 0,
                updated_at: 0,
            }],
            github: Some(PullRequestReviewState {
                pull_request_node_id: "PR".into(),
                viewer_login: "reader".into(),
                viewer_is_author: false,
                pending_review_id: None,
                pending_review_commit: None,
                threads: vec![file_thread("lines", "a.rs", "a\nb")],
            }),
            ..ReviewComments::default()
        };
        comments.refresh_documents();
        let note = comments.document(&note_key(comments.notes[0].id)).unwrap();
        let [MarkdownBlock::BlockQuote(quoted)] = note.blocks() else {
            panic!("{:?}", note.blocks());
        };
        assert!(
            matches!(quoted.as_slice(), [MarkdownBlock::Paragraph(text)] if text.text() == "a\nb")
        );
        let comment = comments.document("C_lines").unwrap();
        assert!(
            matches!(comment.blocks(), [MarkdownBlock::Paragraph(text)] if text.text() == "a\nb")
        );
    }
}
