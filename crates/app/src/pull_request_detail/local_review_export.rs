use std::fmt::Write as _;

use qd_cache::{NoteAnchor, ReviewNote};
use qd_diff::{DiffLineKind, LineOrigin, RawPatchLine};
use qd_github::{LineSide, PullRequest};

use super::lines_label::note_lines_label;
use super::loaded_file::LoadedFile;
use super::review_target::ReviewTarget;
use crate::diff_line_sides::line_number_on;
use crate::display_text::short_sha;

/// Lines of code shown above a note's first line.
const CONTEXT_LINES: usize = 2;

/// What the export says the review is of.
pub struct ReviewExportHeader {
    /// `owner/repo`.
    pub repository: String,
    /// `Pull request #12: Title`, or `Stack #9, layers 1–3 (#10 to #12)`.
    pub subject: String,
    /// `feature → main`.
    pub branches: String,
}

impl ReviewExportHeader {
    /// What the export of `pull_request`'s notes at `target` is of: a
    /// combined range's stack, layers and commits, else the pull request
    /// with its link.
    pub fn for_target(pull_request: &PullRequest, target: &ReviewTarget) -> Self {
        match target {
            ReviewTarget::Combined(range) => {
                let stack_number = pull_request
                    .stack
                    .as_ref()
                    .map_or(0, |membership| membership.number);
                Self {
                    repository: range.repo.full_name(),
                    subject: format!(
                        "stack #{stack_number}, layers {}–{} combined (#{} to #{})",
                        range.first_index + 1,
                        range.last_index + 1,
                        range.first_number,
                        range.last_number
                    ),
                    branches: format!(
                        "base {} → head {}",
                        short_sha(&range.base_sha),
                        short_sha(&range.head_sha)
                    ),
                }
            }
            ReviewTarget::Layer | ReviewTarget::AwaitingStack => Self {
                repository: pull_request.repo.full_name(),
                subject: format!(
                    "pull request #{}: {}",
                    pull_request.number, pull_request.title
                ),
                branches: pull_request.html_url.clone(),
            },
        }
    }
}

/// The local notes as Markdown for an AI agent: what is reviewed, then per
/// file (in diff order) each note with its lines, the code they show and
/// the note itself.
pub fn local_review_markdown(
    header: &ReviewExportHeader,
    notes: &[&ReviewNote],
    files: &[LoadedFile],
) -> String {
    let mut markdown = String::new();
    let _ = writeln!(markdown, "# Review notes: {}", header.subject);
    let _ = writeln!(markdown);
    let _ = writeln!(
        markdown,
        "Repository: `{}` · {}",
        header.repository, header.branches
    );
    let _ = writeln!(markdown);
    let _ = writeln!(
        markdown,
        "Each note names a file and the lines it is about (line numbers of the new version unless marked old), shows that code from the diff, and says what to change. Please address every note."
    );

    // Notes by file in diff order, then by line.
    let file_index = |path: &str| {
        files
            .iter()
            .position(|loaded| loaded.filename() == path)
            .unwrap_or(usize::MAX)
    };
    let mut sorted: Vec<&ReviewNote> = notes.to_vec();
    sorted.sort_by_key(|note| {
        (
            file_index(&note.path),
            note.path.clone(),
            note_line(note),
            note.created_at,
        )
    });

    let mut current_path: Option<&str> = None;
    for note in sorted {
        if current_path != Some(note.path.as_str()) {
            let _ = writeln!(markdown);
            let _ = writeln!(markdown, "## `{}`", note.path);
            current_path = Some(&note.path);
        }
        let _ = writeln!(markdown);
        let _ = writeln!(markdown, "### {}", note_lines_label(&note.anchor));
        if let Some(head) = &note.head_sha {
            let base = note.base_sha.as_deref().unwrap_or("unknown");
            let _ = writeln!(markdown, "Original diff `{base}...{head}`");
        } else if matches!(note.anchor, NoteAnchor::Line { .. }) {
            let _ = writeln!(markdown, "Original revision unknown.");
        }
        if let Some(excerpt) = &note.excerpt {
            let _ = writeln!(markdown);
            let _ = writeln!(markdown, "```diff");
            markdown.push_str(excerpt);
            let _ = writeln!(markdown, "```");
        }
        let _ = writeln!(markdown);
        let _ = writeln!(markdown, "{}", note.body.trim());
    }
    markdown
}

/// The line a note sorts by.
fn note_line(note: &ReviewNote) -> u32 {
    match &note.anchor {
        NoteAnchor::Line {
            line, start_line, ..
        } => start_line.unwrap_or(*line),
        NoteAnchor::Reply { .. } => 0,
    }
}

/// The diff lines from `CONTEXT_LINES` above `first` to `last` on `side`,
/// as `+`/`-`/` ` prefixed lines; `None` when the diff does not show them.
pub(super) fn code_excerpt(
    loaded: &LoadedFile,
    side: LineSide,
    first: u32,
    last: u32,
) -> Option<String> {
    for hunk in loaded.diff.hunks() {
        let mut in_range = hunk.lines.iter().enumerate().filter_map(|(index, line)| {
            (first..=last)
                .contains(&line_number_on(line, side)?)
                .then_some(index)
        });
        let Some(start) = in_range.next() else {
            continue;
        };
        let end = in_range.next_back().unwrap_or(start);
        // A folded row has two original spellings. Advance through the patch only as needed
        // for these rows, leaving the surrounding displayed and expanded context in place.
        let mut original = RawPatchLine::in_patch(loaded.file.patch.as_deref().unwrap_or_default());
        let mut excerpt = String::new();
        for line in &hunk.lines[start.saturating_sub(CONTEXT_LINES)..=end] {
            if line.origin == LineOrigin::FoldedReplacement {
                let number = line_number_on(line, side)?;
                let raw = original.find(|raw| match side {
                    LineSide::Old => raw.old_number == Some(number),
                    LineSide::New => raw.new_number == Some(number),
                })?;
                let _ = writeln!(excerpt, "{}", raw.source);
                continue;
            }
            let marker = match line.kind {
                DiffLineKind::Added => '+',
                DiffLineKind::Removed => '-',
                DiffLineKind::Context => ' ',
            };
            let _ = writeln!(excerpt, "{marker}{}", line.text);
        }
        return Some(excerpt);
    }
    None
}

#[cfg(test)]
mod tests {
    use qd_diff::{DiffOptions, WhitespaceMode};
    use qd_github::PullRequestFile;

    use super::*;

    /// Two hunks of a ten-line file (lines 2 and 8 changed).
    const PATCH: &str = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -7,3 +7,3 @@\n g\n-h\n+H\n i";
    /// The file after the change.
    const TEXT: &str = "a\nB\nc\nd\ne\nf\ng\nH\ni\nj\n";

    /// The file with lines `revealed` (new numbers, end excluded) shown.
    fn revealing(revealed: std::ops::Range<u32>, options: DiffOptions) -> LoadedFile {
        let file = PullRequestFile {
            filename: "a.txt".into(),
            previous_filename: None,
            status: "modified".into(),
            additions: 2,
            deletions: 2,
            patch: Some(PATCH.into()),
            sha: None,
        };
        LoadedFile::build_revealing(file, options, TEXT, revealed).unwrap()
    }

    /// A note on revealed lines quotes them as context, with the two lines
    /// above it, revealed or from the patch.
    #[test]
    fn excerpt_of_revealed_lines_is_context() {
        let file = revealing(4..7, DiffOptions::default());
        assert_eq!(
            code_excerpt(&file, LineSide::New, 5, 6).as_deref(),
            Some(" c\n d\n e\n f\n")
        );
        let below = revealing(10..11, DiffOptions::default());
        assert_eq!(
            code_excerpt(&below, LineSide::New, 10, 10).as_deref(),
            Some("+H\n i\n j\n")
        );
    }

    /// A range across the former boundary of two hunks joined by revealed
    /// lines quotes every line between, changes included, in diff order,
    /// with whitespace folding on too.
    #[test]
    fn excerpt_across_a_former_hunk_boundary() {
        for whitespace in [WhitespaceMode::Show, WhitespaceMode::Ignore] {
            let file = revealing(
                4..7,
                DiffOptions {
                    whitespace,
                    ..DiffOptions::default()
                },
            );
            assert_eq!(
                code_excerpt(&file, LineSide::New, 3, 8).as_deref(),
                Some("-b\n+B\n c\n d\n e\n f\n g\n-h\n+H\n"),
                "{whitespace:?}"
            );
            assert_eq!(
                code_excerpt(&file, LineSide::Old, 6, 8).as_deref(),
                Some(" d\n e\n f\n g\n-h\n"),
                "{whitespace:?}"
            );
        }
    }

    /// Lines the diff does not show have no excerpt.
    #[test]
    fn no_excerpt_for_lines_not_shown() {
        let file = revealing(10..11, DiffOptions::default());
        assert_eq!(code_excerpt(&file, LineSide::New, 5, 5), None);
    }
}
