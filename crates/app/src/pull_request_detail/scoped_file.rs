use std::sync::Arc;

use qd_diff::FileDiff;

/// One file Find searches: its index among the loaded files and the diff
/// the pane shows for it (with any revealed context).
#[derive(Clone)]
pub(super) struct ScopedFile {
    pub file: usize,
    pub diff: Arc<FileDiff>,
}
