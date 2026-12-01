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
    /// taken for it.
    pub fn loaded_index(&self, files: &[LoadedFile]) -> Option<usize> {
        let is_same_file = |file: &LoadedFile| {
            file.filename() == self.filename && file.fingerprint == self.fingerprint
        };
        match files.get(self.index) {
            Some(file) if is_same_file(file) => Some(self.index),
            Some(_) | None => files.iter().position(is_same_file),
        }
    }
}
