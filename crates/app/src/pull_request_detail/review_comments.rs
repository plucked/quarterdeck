use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::SharedString;
use qd_cache::{NoteAnchor, NoteDestination, NoteId, ReviewNote, ReviewSummary};
use qd_github::{LineSide, PullRequestReviewState, ReviewEvent, ReviewThread, ThreadSubjectType};
use qd_markdown::MarkdownDocument;

use super::comment_card::CommentCard;
use super::comment_scope::CommentScope;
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
                cards.push(PlacedCard {
                    card: CommentCard::Thread {
                        thread: index,
                        replies,
                    },
                    path: thread.path.clone(),
                    anchor: thread_anchor(thread),
                    start_line: thread.start_line,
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
    /// forgets the documents of comments that are gone.
    pub fn refresh_documents(&mut self) {
        let mut bodies: Vec<(String, &str)> = self
            .notes
            .iter()
            .map(|note| (note_key(note.id), note.body.as_str()))
            .collect();
        if let Some(state) = &self.github {
            bodies.extend(
                state
                    .threads
                    .iter()
                    .flat_map(|thread| &thread.comments)
                    .map(|comment| (comment.id.clone(), comment.body.as_str())),
            );
        }
        let mut documents = HashMap::new();
        for (key, body) in bodies {
            let document = match self.documents.remove(&key) {
                Some((parsed_body, document)) if parsed_body == body => document,
                Some(_) | None => Arc::new(MarkdownDocument::parse(body)),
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

/// The line a GitHub conversation sits under: its line on its side; none
/// for an outdated one (its line is gone) and none for a conversation on the
/// whole file, whose `line` 1 is GitHub's placeholder, not a line.
fn thread_anchor(thread: &ReviewThread) -> Option<(LineSide, u32)> {
    match thread.subject_type {
        ThreadSubjectType::Line => thread.line.map(|line| (thread.side, line)),
        ThreadSubjectType::File => None,
    }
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
}
