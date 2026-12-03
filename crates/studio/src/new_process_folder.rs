use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many names `new_process_folder` tries before it gives up. A name is
/// taken only by a folder an earlier process with the same pid left at the
/// same instant, so the second name practically always is free.
const MAX_FOLDER_ATTEMPTS: usize = 8;

/// The number the next process folder of this process gets: it makes the
/// name unique within the process, since the clock alone does not (macOS
/// reports the time in whole microseconds, so two threads asking at once
/// read the same time).
static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

/// A new, empty folder under `parent` named `<prefix><pid>-<nanoseconds>-<n>`:
/// this process's id, the time and this process's folder count, so no two
/// callers ever share one, and an orphan of a dead process can be told apart
/// (`clean_orphan_workspaces` reads the pid). The folder is created by this
/// call alone: a name that already exists is never reused but replaced by
/// the next one, up to `MAX_FOLDER_ATTEMPTS` names.
pub(crate) fn new_process_folder(parent: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    // The parent may not exist yet (the first review workspace).
    std::fs::create_dir_all(parent)?;

    // `create_dir` fails on an existing folder, so a folder is never shared.
    for _ in 0..MAX_FOLDER_ATTEMPTS {
        let folder = parent.join(process_folder_name(prefix));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        ErrorKind::AlreadyExists,
        format!(
            "every one of {MAX_FOLDER_ATTEMPTS} folder names under {} was taken",
            parent.display()
        ),
    ))
}

/// The next name `<prefix><pid>-<nanoseconds>-<n>` of this process: `n`
/// counts up on every call.
fn process_folder_name(prefix: &str) -> String {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let number = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{}-{started}-{number}", std::process::id())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Barrier;

    use super::*;

    /// How many threads ask for a folder at the same instant.
    const SIMULTANEOUS_FOLDERS: usize = 32;

    /// Folders asked for at the same instant by threads of one process are
    /// all distinct, each new and empty, and named `<prefix><pid>-…`.
    #[test]
    fn simultaneous_folders_are_distinct() {
        // Set up: every thread waits at the barrier, then asks at once.
        let parent = tempfile::tempdir().unwrap();
        let barrier = Barrier::new(SIMULTANEOUS_FOLDERS);
        let folders: Vec<PathBuf> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..SIMULTANEOUS_FOLDERS)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        new_process_folder(parent.path(), "probe-").unwrap()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect()
        });

        // Expect: as many folders as threads, none shared, each named after this process.
        let distinct: HashSet<&PathBuf> = folders.iter().collect();
        assert_eq!(distinct.len(), SIMULTANEOUS_FOLDERS);
        let own_prefix = format!("probe-{}-", std::process::id());
        for folder in &folders {
            assert!(folder.is_dir());
            let name = folder.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with(&own_prefix), "{name}");
        }
    }
}
