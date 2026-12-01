//! `rename_prefix`: what a renamed file's label shows before its path.

use crate::file_path_parts::FilePathParts;

/// What joins a rename's old part to the new path.
pub const RENAME_ARROW: &str = " → ";

/// The text shown before `path` for a file renamed from `previous`. A move
/// that keeps the file name shows only the old directory (`a/b/ → `), so
/// the part that changed is not hidden behind a repeated name; any other
/// rename, and a move out of the repository root, shows the whole old path
/// (`a/old.rs → `).
pub fn rename_prefix(previous: &str, path: &str) -> String {
    let old = FilePathParts::of(previous);
    let new = FilePathParts::of(path);
    let is_move_keeping_the_name = old.name() == new.name() && !old.directory().is_empty();
    let shown = if is_move_keeping_the_name {
        old.directory()
    } else {
        previous
    };
    format!("{shown}{RENAME_ARROW}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A move keeping the name shows the old directory only.
    #[test]
    fn move_keeping_the_name_shows_the_old_directory() {
        assert_eq!(
            rename_prefix("src/gadgets/gadget.rs", "src/widgets/gadget.rs"),
            "src/gadgets/ → "
        );
    }

    /// A rename that changes the name shows the whole old path.
    #[test]
    fn new_name_shows_the_whole_old_path() {
        assert_eq!(
            rename_prefix("src/widgets/gadget.rs", "src/widgets/sprocket.rs"),
            "src/widgets/gadget.rs → "
        );
    }

    /// A move out of the root has no old directory: the old path (its name) shows.
    #[test]
    fn move_from_the_root_shows_the_old_name() {
        assert_eq!(rename_prefix("gadget.rs", "src/gadget.rs"), "gadget.rs → ");
    }
}
