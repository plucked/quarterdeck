use qd_cache::PatchFingerprint;

use super::loaded_file::LoadedFile;

/// A file a prompt filter run judges, as it was when the run started: its
/// index among the loaded files, its name and its patch's fingerprint, so a
/// match is applied only to the same file at the same patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CandidateFile {
    pub index: usize,
    pub filename: String,
    pub fingerprint: PatchFingerprint,
}

impl CandidateFile {
    /// Every loaded file `is_viewed` does not hold, in load order: all of
    /// the shown review's unviewed files, whatever the search text and the
    /// Kind and Type chips show, since a filter run decides by content.
    pub fn unviewed(files: &[LoadedFile], is_viewed: impl Fn(&str) -> bool) -> Vec<Self> {
        files
            .iter()
            .enumerate()
            .filter(|(_, file)| !is_viewed(file.filename()))
            .map(|(index, file)| Self {
                index,
                filename: file.filename().to_owned(),
                fingerprint: file.fingerprint,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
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

    /// Viewed files are left out; the rest keep their load index, name and fingerprint.
    #[test]
    fn candidates_are_the_unviewed_files() {
        let files = [
            loaded("a.rs", "one"),
            loaded("b.rs", "two"),
            loaded("c.rs", "three"),
        ];
        let candidates = CandidateFile::unviewed(&files, |name| name == "b.rs");
        assert_eq!(
            candidates,
            [
                CandidateFile {
                    index: 0,
                    filename: "a.rs".into(),
                    fingerprint: files[0].fingerprint,
                },
                CandidateFile {
                    index: 2,
                    filename: "c.rs".into(),
                    fingerprint: files[2].fingerprint,
                },
            ]
        );
        assert_eq!(CandidateFile::unviewed(&files, |_| true), []);
    }
}
