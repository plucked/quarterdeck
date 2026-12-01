use qd_github::PullRequestFile;

/// FNV-1a 64-bit parameters: a small hash that stays the same across Rust
/// versions and platforms, unlike `std`'s hasher, so stored values compare.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
/// Separates the hashed fields, so moving text between them changes the hash.
const FIELD_SEPARATOR: u8 = 0;

/// A stable fingerprint of a changed file's patch: equal fingerprints mean
/// the file shows the same change. Stored with a viewed mark to tell whether
/// the file changed since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PatchFingerprint(u64);

impl PatchFingerprint {
    /// Fingerprints the file's name, status and patch.
    pub fn of(file: &PullRequestFile) -> Self {
        Self::at_revision(file, None)
    }

    /// Whether `file`'s fingerprint at a revision includes that revision's
    /// head and base commits: a file with neither a patch nor a blob SHA (a
    /// pure rename or mode change read from a whole diff) cannot be told
    /// apart otherwise, so every new revision changes its fingerprint even
    /// when the file did not change.
    pub fn is_revision_scoped(file: &PullRequestFile) -> bool {
        file.patch.is_none() && file.sha.is_none()
    }

    /// A patchless, unidentified blob can only be matched within its original revision.
    pub fn at_revision(
        file: &PullRequestFile,
        revision: Option<&qd_github::PullRequestRevision>,
    ) -> Self {
        let fields = [
            file.filename.as_bytes(),
            file.status.as_bytes(),
            file.patch.as_deref().unwrap_or_default().as_bytes(),
        ];
        let mut hash = FNV_OFFSET_BASIS;
        let patchless = [
            file.sha.as_deref().unwrap_or(""),
            file.previous_filename.as_deref().unwrap_or(""),
        ];
        for field in fields.into_iter().chain(
            patchless
                .iter()
                .filter(|_| file.patch.is_none())
                .map(|s| s.as_bytes())
                .chain(
                    revision
                        .filter(|_| Self::is_revision_scoped(file))
                        .into_iter()
                        .flat_map(|r| [r.head_sha.as_bytes(), r.base_sha.as_bytes()]),
                ),
        ) {
            for byte in field.iter().chain([&FIELD_SEPARATOR]) {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
        Self(hash)
    }

    /// The value as stored in SQLite's signed integer column (same bits).
    pub(crate) fn as_sql_integer(self) -> i64 {
        self.0.cast_signed()
    }

    /// Reads a stored value back (same bits).
    pub(crate) fn from_sql_integer(value: i64) -> Self {
        Self(value.cast_unsigned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_pull_requests::sample_file;

    /// Only a file with neither a patch nor a blob SHA is fingerprinted
    /// with its revision, and only it changes with a new one.
    #[test]
    fn only_unidentified_patchless_files_are_revision_scoped() {
        let revision = |head: &str| qd_github::PullRequestRevision {
            head_sha: head.into(),
            base_sha: "base".into(),
        };
        let renamed = PullRequestFile {
            patch: None,
            sha: None,
            previous_filename: Some("old.rs".into()),
            ..sample_file("a.rs")
        };
        assert!(PatchFingerprint::is_revision_scoped(&renamed));
        assert_ne!(
            PatchFingerprint::at_revision(&renamed, Some(&revision("one"))),
            PatchFingerprint::at_revision(&renamed, Some(&revision("two")))
        );
        let patched = file("+a");
        assert!(!PatchFingerprint::is_revision_scoped(&patched));
        assert_eq!(
            PatchFingerprint::at_revision(&patched, Some(&revision("one"))),
            PatchFingerprint::at_revision(&patched, Some(&revision("two")))
        );
    }

    /// A file whose patch is `patch`.
    fn file(patch: &str) -> PullRequestFile {
        PullRequestFile {
            patch: Some(patch.into()),
            ..sample_file("a.rs")
        }
    }

    /// The same patch always gives the same fingerprint, a different one another.
    #[test]
    fn fingerprint_follows_patch() {
        assert_eq!(
            PatchFingerprint::of(&file("+a")),
            PatchFingerprint::of(&file("+a"))
        );
        assert_ne!(
            PatchFingerprint::of(&file("+a")),
            PatchFingerprint::of(&file("+b"))
        );
    }

    #[test]
    fn binary_changes_invalidate_viewed_marks() {
        let mut binary = file("");
        binary.patch = None;
        binary.sha = Some("abc".into());
        let first = PatchFingerprint::of(&binary);
        binary.sha = Some("def".into());
        assert_ne!(first, PatchFingerprint::of(&binary));
    }

    /// The stored integer reads back as the same fingerprint, high bit included.
    #[test]
    fn sql_integer_round_trips() {
        let fingerprint = PatchFingerprint(u64::MAX - 7);
        assert_eq!(
            PatchFingerprint::from_sql_integer(fingerprint.as_sql_integer()),
            fingerprint
        );
    }
}
