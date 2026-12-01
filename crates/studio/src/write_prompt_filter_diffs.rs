use std::collections::HashSet;
use std::io::Write as _;
use std::path::Path;

use crate::escaped_path::escaped_path;
use crate::{CandidateDiff, PromptFilterCandidate, WorkspaceDiff};

/// What starts the first line of every diff file a prompt filter run
/// writes, before the repository path the file belongs to.
pub(crate) const DIFF_HEADER_PREFIX: &str = "path: ";

/// Writes the diff of each candidate with `CandidateDiff::File` to
/// `folder/diffs/<path>.diff`, its first line `path: <path>` naming the
/// file it belongs to (control characters escaped), and returns the paths
/// whose file holds their own diff.
///
/// A file is created new, never overwritten: two paths the file system
/// takes for one name (case or Unicode normalization) leave the later one
/// out, which keeps the earlier file's diff under its own header. A path
/// leaving the folder, or a name the file system refuses, is left out too.
/// The run lets the agent match no candidate whose file was left out.
pub(crate) fn write_prompt_filter_diffs<'a>(
    folder: &Path,
    candidates: &'a [PromptFilterCandidate],
) -> HashSet<&'a str> {
    let mut written = HashSet::new();
    for candidate in candidates {
        let CandidateDiff::File(listing) = &candidate.diff else {
            continue;
        };
        let Some(file) = WorkspaceDiff::file_in(folder, &candidate.path) else {
            continue;
        };
        if write_new_diff_file(&file, &candidate.path, listing).is_ok() {
            written.insert(candidate.path.as_str());
        }
    }
    written
}

/// Creates `file` (and its folders) with the header naming `path`, then
/// `listing`. Fails when a file or folder of that name exists; a file it
/// created but could not fill is removed, so no half-written diff stays.
fn write_new_diff_file(file: &Path, path: &str, listing: &str) -> std::io::Result<()> {
    // Create the folders, then the file itself only when nothing is there yet.
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut created = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)?;

    // Write the header and the listing; a failure removes what was started.
    let filled = writeln!(created, "{DIFF_HEADER_PREFIX}{}", escaped_path(path))
        .and_then(|()| created.write_all(listing.as_bytes()));
    if filled.is_err() {
        let _ = std::fs::remove_file(file);
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A candidate with a diff file of `listing`.
    fn with_file(path: &str, listing: &str) -> PromptFilterCandidate {
        PromptFilterCandidate {
            path: path.into(),
            diff: CandidateDiff::File(listing.into()),
        }
    }

    /// Every diff file starts with the path it belongs to; only file diffs are written.
    #[test]
    fn writes_a_header_naming_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let candidates = [
            with_file("src/lib.rs", "     1      1   a\n"),
            PromptFilterCandidate {
                path: "logo.png".into(),
                diff: CandidateDiff::NoFile,
            },
            PromptFilterCandidate {
                path: "hidden.rs".into(),
                diff: CandidateDiff::Unmatchable,
            },
        ];
        let written = write_prompt_filter_diffs(folder.path(), &candidates);
        assert_eq!(written, HashSet::from(["src/lib.rs"]));
        assert_eq!(
            std::fs::read_to_string(folder.path().join("diffs/src/lib.rs.diff")).unwrap(),
            "path: src/lib.rs\n     1      1   a\n"
        );
        assert!(!folder.path().join("diffs/logo.png.diff").exists());
        assert!(!folder.path().join("diffs/hidden.rs.diff").exists());
    }

    /// An existing file is never overwritten: the later of two paths for one file is left out.
    #[test]
    fn never_overwrites_an_existing_file() {
        // Set up: a file already where the second candidate's diff would go.
        let folder = tempfile::tempdir().unwrap();
        let taken = folder.path().join("diffs/src/auth.rs.diff");
        std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
        std::fs::write(&taken, "path: src/Auth.rs\nfirst\n").unwrap();

        // Act: write a candidate that names the same file, and one that leaves the folder.
        let candidates = [
            with_file("src/auth.rs", "second\n"),
            with_file("../escape.rs", "escaped\n"),
        ];
        let written = write_prompt_filter_diffs(folder.path(), &candidates);

        // Expect: nothing written, the first file kept as it was.
        assert!(written.is_empty());
        assert_eq!(
            std::fs::read_to_string(&taken).unwrap(),
            "path: src/Auth.rs\nfirst\n"
        );
        assert!(!folder.path().join("escape.rs.diff").exists());
    }
}
