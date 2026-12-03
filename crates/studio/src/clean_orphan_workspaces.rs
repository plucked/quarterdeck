use std::path::Path;
use std::process::{Command, Stdio};

use super::prepare_workspace::WORKSPACE_PREFIX;
use super::run_prompt_filter::{FILTER_FOLDER_PREFIX, filter_folder_parent};

/// Removes the review workspaces under `root` whose app process is gone (a
/// crash or a forced quit during a run); a running app's workspaces (a
/// release and a development build share the folder) are left alone.
/// Returns how many were removed.
pub fn clean_orphan_workspaces(root: &Path) -> usize {
    remove_orphan_folders(root, WORKSPACE_PREFIX)
}

/// Removes the prompt filter run folders
/// (`$TMPDIR/quarterdeck-filter-<pid>-<nanos>-<n>/`) whose app process is gone:
/// a quit or crash during a run skips the run's own removal. A live
/// process's folders, this app's runs included, are left alone. Returns how
/// many were removed.
pub fn clean_orphan_filter_folders() -> usize {
    remove_orphan_folders(&filter_folder_parent(), FILTER_FOLDER_PREFIX)
}

/// Removes the folders under `root` named `<prefix><pid>-…` (as
/// `new_process_folder` names them) whose process `pid` is not running;
/// anything else there is left alone.
fn remove_orphan_folders(root: &Path, prefix: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        // Only folders named `<prefix><pid>-…` are ours.
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(prefix))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if !is_process_running(pid) && std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Whether a process with `pid` exists: `kill -0` sends no signal and
/// succeeds only for a live process.
fn is_process_running(pid: u32) -> bool {
    pid == std::process::id()
        || Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_process_folder::new_process_folder;

    /// A filter folder whose process is gone is removed; this process's
    /// folder (named by `new_process_folder`), a review workspace and other
    /// folders are left alone.
    #[test]
    fn sweeps_orphan_filter_folders_only() {
        // Set up: as the system's temporary folder would hold them.
        let root = tempfile::tempdir().unwrap();
        // Process ids this high are not handed out on macOS (the limit is 99999).
        let orphan = root
            .path()
            .join(format!("{FILTER_FOLDER_PREFIX}999999-1-0"));
        let live = new_process_folder(root.path(), FILTER_FOLDER_PREFIX).unwrap();
        let workspace = root.path().join(format!("{WORKSPACE_PREFIX}999999-1-0"));
        let other = root.path().join("quarterdeck-filter-notes");
        for folder in [&orphan, &live, &workspace, &other] {
            std::fs::create_dir_all(folder.join("diffs")).unwrap();
        }

        // Act and expect: only the orphan goes.
        assert_eq!(remove_orphan_folders(root.path(), FILTER_FOLDER_PREFIX), 1);
        assert!(!orphan.exists());
        assert!(live.exists() && workspace.exists() && other.exists());
    }
}
