use std::collections::HashMap;

use qd_cache::PatchFingerprint;

use super::loaded_file::LoadedFile;

/// A file a prompt filter run matched: where it was among the loaded files,
/// its name and patch fingerprint when the run started, and the agent's
/// one-line reason. The reason is agent-written text and is only ever shown
/// as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MatchedFile {
    pub index: usize,
    pub filename: String,
    pub fingerprint: PatchFingerprint,
    pub reason: String,
}

impl MatchedFile {
    /// Where the matched file is among `files`: at its index while the
    /// files are those the run judged, else found by name; only under the
    /// same name with the patch the run judged, so a changed file is never
    /// taken for it. Scans `files` when the index misses: for one lookup.
    pub fn loaded_index(&self, files: &[LoadedFile]) -> Option<usize> {
        self.loaded_index_with(files, |filename| {
            files.iter().position(|file| file.filename() == filename)
        })
    }

    /// `loaded_index` with the name lookup of `by_name` (each loaded
    /// file's first index by name, built once), for many matches at once.
    pub fn loaded_index_in(
        &self,
        files: &[LoadedFile],
        by_name: &HashMap<&str, usize>,
    ) -> Option<usize> {
        self.loaded_index_with(files, |filename| by_name.get(filename).copied())
    }

    /// The index check, then `find_by_name` when the files moved; either
    /// way only a file with the judged patch counts.
    fn loaded_index_with(
        &self,
        files: &[LoadedFile],
        find_by_name: impl FnOnce(&str) -> Option<usize>,
    ) -> Option<usize> {
        let is_same_file = |file: &LoadedFile| {
            file.filename() == self.filename && file.fingerprint == self.fingerprint
        };
        match files.get(self.index) {
            Some(file) if is_same_file(file) => Some(self.index),
            Some(_) | None => find_by_name(&self.filename)
                .filter(|&index| files.get(index).is_some_and(is_same_file)),
        }
    }
}
