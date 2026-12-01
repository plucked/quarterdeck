//! `FilePathParts`: a file path split into its directory and its file name.

/// A repository file path as its directory and its file name, split at the
/// last `/`. Shared by everything that shows or matches the two apart: the
/// file path label, navigation rows, the find bar and fuzzy file search.
/// Not checked: any text splits, a path without `/` is all name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilePathParts<'a> {
    directory: &'a str,
    name: &'a str,
}

impl<'a> FilePathParts<'a> {
    /// Splits `path` after its last `/`.
    pub fn of(path: &'a str) -> Self {
        match path.rfind('/') {
            Some(slash) => {
                let (directory, name) = path.split_at(slash + 1);
                Self { directory, name }
            }
            None => Self {
                directory: "",
                name: path,
            },
        }
    }

    /// The directory with its trailing `/` (`src/widgets/`), empty at the root.
    pub fn directory(self) -> &'a str {
        self.directory
    }

    /// The directory without its trailing `/` (`src/widgets`), empty at the root.
    pub fn parent(self) -> &'a str {
        self.directory.strip_suffix('/').unwrap_or(self.directory)
    }

    /// The file name, the part after the last `/` (`gadget.rs`).
    pub fn name(self) -> &'a str {
        self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A nested path splits after its last slash; the directory keeps it, the parent drops it.
    #[test]
    fn nested_path_splits_after_the_last_slash() {
        let parts = FilePathParts::of("src/widgets/gadget.rs");
        assert_eq!(parts.directory(), "src/widgets/");
        assert_eq!(parts.parent(), "src/widgets");
        assert_eq!(parts.name(), "gadget.rs");
    }

    /// A file at the repository root has no directory.
    #[test]
    fn root_file_is_all_name() {
        let parts = FilePathParts::of("README.md");
        assert_eq!(parts.directory(), "");
        assert_eq!(parts.parent(), "");
        assert_eq!(parts.name(), "README.md");
    }
}
