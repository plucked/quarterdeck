use qd_studio::{ClaudeModel, PromptFilterMatch};

use super::candidate_file::CandidateFile;
use super::loaded_file::LoadedFile;
use super::matched_file::MatchedFile;
use super::prompt_filter_snapshot::PromptFilterSnapshot;

/// A finished prompt filter run the reviewer has not dismissed: the files
/// it matched with their reasons, what it was made for, how many files it
/// judged, the model that ran, what it cost, and how many files the
/// reviewer marked viewed from it (`None` until they did). Nothing is
/// applied without the reviewer's click.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PromptFilterResult {
    pub snapshot: PromptFilterSnapshot,
    pub matches: Vec<MatchedFile>,
    pub candidate_count: usize,
    pub model: ClaudeModel,
    pub cost_usd: Option<f64>,
    pub marked: Option<usize>,
}

impl PromptFilterResult {
    /// The result of a run over `candidates` that answered `matches`. A
    /// match names one of the candidates (the run refuses other paths); one
    /// that does not is left out rather than guessed at.
    pub fn new(
        snapshot: PromptFilterSnapshot,
        candidates: &[CandidateFile],
        matches: Vec<PromptFilterMatch>,
        model: ClaudeModel,
        cost_usd: Option<f64>,
    ) -> Self {
        let matches = matches
            .into_iter()
            .filter_map(|matched| {
                let candidate = candidates
                    .iter()
                    .find(|candidate| candidate.filename == matched.path)?;
                Some(MatchedFile {
                    index: candidate.index,
                    filename: candidate.filename.clone(),
                    fingerprint: candidate.fingerprint,
                    reason: matched.reason,
                })
            })
            .collect();
        Self {
            snapshot,
            matches,
            candidate_count: candidates.len(),
            model,
            cost_usd,
            marked: None,
        }
    }

    /// The loaded-file indexes that applying the result marks viewed: each
    /// match whose file is still loaded under its name with the patch it
    /// was judged at and is not viewed, each once, in match order.
    pub fn files_to_mark(
        &self,
        files: &[LoadedFile],
        is_viewed: impl Fn(&str) -> bool,
    ) -> Vec<usize> {
        let mut indexes: Vec<usize> = Vec::new();
        for matched in &self.matches {
            if let Some(index) = matched.loaded_index(files)
                && !is_viewed(&matched.filename)
                && !indexes.contains(&index)
            {
                indexes.push(index);
            }
        }
        indexes
    }

    /// The summary line: how many judged files match, or how many were marked viewed.
    pub fn summary(&self) -> String {
        match (self.marked, self.matches.len()) {
            (Some(marked), _) => format!("Marked {marked} viewed"),
            (None, 0) => "No files match".into(),
            (None, matched) => format!("{matched} of {} files match", self.candidate_count),
        }
    }

    /// The model that ran and, when known, what the run cost.
    pub fn run_details(&self) -> String {
        match self.cost_usd {
            Some(cost) => format!("{} · ${cost:.2}", self.model.label()),
            None => self.model.label().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_cache::ReviewScope;
    use qd_diff::DiffOptions;
    use qd_github::PullRequestFile;

    use super::*;

    /// A modified file `filename` adding `line`.
    fn loaded(filename: &str, line: &str) -> LoadedFile {
        LoadedFile::build(
            PullRequestFile {
                filename: filename.into(),
                previous_filename: None,
                status: "modified".into(),
                additions: 1,
                deletions: 1,
                patch: Some(format!("@@ -1 +1 @@\n-old\n+{line}\n")),
                sha: None,
            },
            DiffOptions::default(),
        )
    }

    /// The snapshot every result here was made for.
    fn snapshot() -> PromptFilterSnapshot {
        PromptFilterSnapshot {
            scope: ReviewScope::PullRequest(1),
            head_sha: Some("head".into()),
            base_sha: Some("base".into()),
        }
    }

    /// A match of `path` with a short reason.
    fn matched(path: &str) -> PromptFilterMatch {
        PromptFilterMatch {
            path: path.into(),
            reason: format!("{path} only moves code"),
        }
    }

    /// A result over every file of `files` matching `paths`.
    fn result_over(files: &[LoadedFile], paths: &[&str]) -> PromptFilterResult {
        let candidates = CandidateFile::unviewed(files, |_| false);
        PromptFilterResult::new(
            snapshot(),
            &candidates,
            paths.iter().map(|path| matched(path)).collect(),
            ClaudeModel::Sonnet,
            Some(0.25),
        )
    }

    /// Matches keep their candidate's index and fingerprint; a path no candidate has is left out.
    #[test]
    fn matches_take_their_candidates_identity() {
        let files = [loaded("a.rs", "one"), loaded("b.rs", "two")];
        let result = result_over(&files, &["b.rs", "elsewhere.rs"]);
        assert_eq!(
            result.matches,
            [MatchedFile {
                index: 1,
                filename: "b.rs".into(),
                fingerprint: files[1].fingerprint,
                reason: "b.rs only moves code".into(),
            }]
        );
        assert_eq!(result.candidate_count, 2);
    }

    /// Only unviewed matches still loaded at their judged patch are marked, each once.
    #[test]
    fn marks_only_unviewed_matches_at_their_judged_patch() {
        // Four files judged; three match, one of them twice.
        let judged = [
            loaded("a.rs", "one"),
            loaded("b.rs", "two"),
            loaded("c.rs", "three"),
            loaded("d.rs", "four"),
        ];
        let result = result_over(&judged, &["a.rs", "b.rs", "c.rs", "d.rs", "a.rs"]);

        // Unchanged: every unviewed match, duplicates once.
        assert_eq!(result.files_to_mark(&judged, |_| false), [0, 1, 2, 3]);

        // Already viewed by now: left out.
        assert_eq!(
            result.files_to_mark(&judged, |name| name == "b.rs"),
            [0, 2, 3]
        );

        // `c.rs` changed its patch, `d.rs` is gone, and `a.rs` moved to another index.
        let now = [
            loaded("b.rs", "two"),
            loaded("a.rs", "one"),
            loaded("c.rs", "changed"),
        ];
        assert_eq!(result.files_to_mark(&now, |_| false), [1, 0]);
    }

    /// The summary counts matches of judged files, says when none match, and what was marked.
    #[test]
    fn summary_says_what_matched_and_what_was_marked() {
        let files = [loaded("a.rs", "one"), loaded("b.rs", "two")];
        let mut result = result_over(&files, &["a.rs"]);
        assert_eq!(result.summary(), "1 of 2 files match");
        assert_eq!(result.run_details(), "Sonnet · $0.25");
        result.marked = Some(1);
        assert_eq!(result.summary(), "Marked 1 viewed");

        let mut none = result_over(&files, &[]);
        none.cost_usd = None;
        assert_eq!(none.summary(), "No files match");
        assert_eq!(none.run_details(), "Sonnet");
    }
}
