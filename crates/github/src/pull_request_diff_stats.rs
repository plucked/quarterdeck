/// Summary diff counts of a pull request as reported by GitHub: lines added,
/// lines removed, and changed files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PullRequestDiffStats {
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
}
