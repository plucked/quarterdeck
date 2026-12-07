use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use qd_cache::GitHubCache;
use qd_github::{PullRequest, PullRequestState};

use crate::finishes_here::FinishesHere;
use crate::listed_copy::listed_copy;

/// The cache, shared by the views and the background tasks they spawn, which
/// end independently of each other. Clones share one connection, and one
/// record of the merges and closes done here this session, which every read
/// cached through [`Self::cache_pull_request_read`] respects.
#[derive(Clone)]
pub struct SharedCache {
    cache: Arc<Mutex<GitHubCache>>,
    /// Behind its own lock, so recording a finish on the main thread never
    /// waits for a database write.
    finishes_here: Arc<Mutex<FinishesHere>>,
}

impl SharedCache {
    pub fn new(cache: GitHubCache) -> Self {
        Self {
            cache: Arc::new(Mutex::new(cache)),
            finishes_here: Arc::default(),
        }
    }

    /// Locks the cache for one read or write.
    ///
    /// A poisoned lock is used as is: every cache write is a single statement
    /// or one SQLite transaction, so a panic while holding the lock leaves the
    /// database consistent.
    pub fn lock(&self) -> MutexGuard<'_, GitHubCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Locks the session's record of finishes here.
    ///
    /// A poisoned lock is used as is: a record is one push and one pop on a
    /// queue of plain values, so a panic leaves it whole.
    fn lock_finishes_here(&self) -> MutexGuard<'_, FinishesHere> {
        self.finishes_here
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers for the session that pull request `id` was merged or closed
    /// here at `finished_at`, so no read answering later undoes it, also
    /// when no cached row records it (`GitHubCache::set_finished_state`
    /// changes nothing without one).
    pub fn record_finish(&self, id: u64, state: PullRequestState, finished_at: &str) {
        self.lock_finishes_here().record(id, state, finished_at);
    }

    /// `read` (a pull request just read from GitHub) as the merges and
    /// closes done here this session leave it ([`FinishesHere::apply`]):
    /// what a direct read is taken as before anything else.
    pub fn after_finishes_here(&self, read: PullRequest) -> PullRequest {
        self.lock_finishes_here().apply(read)
    }

    /// Caches `read`, a pull request just read from GitHub (its issue), as
    /// the session's finishes here ([`Self::after_finishes_here`]), then the
    /// cached row take it by [`listed_copy`]: a read asked before a
    /// merge or close done here was recorded on the row (`set_finished_state`)
    /// can answer after it, so it never undoes a cached merge, nor a close
    /// unless the read is newer. The row is read and written under one
    /// lock, so a finish recorded before or after holds either way. A row
    /// that no longer reads is replaced. Returns the copy cached.
    ///
    /// The app's only way to cache a read: `crates/app/clippy.toml`
    /// disallows `GitHubCache::put_pull_request`, which stores a read as
    /// is, everywhere else in the app.
    ///
    /// Blocking: runs on the background executor.
    pub fn cache_pull_request_read(&self, read: PullRequest) -> anyhow::Result<PullRequest> {
        // A finish here this session first: it holds without a cached row.
        let read = self.after_finishes_here(read);
        let mut cache = self.lock();
        // The row as cached, a finish recorded here included.
        let cached = cache.pull_request(read.id).ok().flatten();
        let copy = match cached {
            Some(cached) => listed_copy(&cached, &read),
            None => read,
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "the one write of a read, after the rule above"
        )]
        cache.put_pull_request(&copy)?;
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{RepoRef, User};

    use super::*;

    fn pull_request(id: u64, state: PullRequestState, updated_at: &str) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: "Gadget".into(),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state,
            created_at: String::new(),
            updated_at: updated_at.into(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// The cached state of pull request `id`, with its `updated_at`.
    fn cached(cache: &SharedCache, id: u64) -> (PullRequestState, String) {
        let row = cache.lock().pull_request(id).unwrap().unwrap();
        (row.state, row.updated_at)
    }

    /// A read answering after a merge or close recorded here keeps it on
    /// the cached row (the newer title taken); a newer reopen is taken; a
    /// pull request not cached is stored as read.
    #[test]
    fn a_read_never_undoes_a_finish_cached_here() {
        let directory = tempfile::tempdir().unwrap();
        let cache = SharedCache::new(GitHubCache::open(&directory.path().join("cache")).unwrap());
        for id in [1, 2] {
            cache
                .cache_pull_request_read(pull_request(id, PullRequestState::Open, "t1"))
                .unwrap();
        }
        {
            let mut cache = cache.lock();
            cache
                .set_finished_state(1, PullRequestState::Merged, "t5")
                .unwrap();
            cache
                .set_finished_state(2, PullRequestState::Closed, "t5")
                .unwrap();
        }

        // Answers asked before the finishes (open, t4).
        let mut lagging = pull_request(1, PullRequestState::Open, "t4");
        lagging.title = "Renamed".into();
        let copy = cache.cache_pull_request_read(lagging).unwrap();
        assert_eq!(
            (copy.state, copy.title.as_str()),
            (PullRequestState::Merged, "Renamed")
        );
        assert_eq!(cached(&cache, 1), (PullRequestState::Merged, "t5".into()));
        cache
            .cache_pull_request_read(pull_request(2, PullRequestState::Open, "t4"))
            .unwrap();
        assert_eq!(cached(&cache, 2), (PullRequestState::Closed, "t5".into()));

        // A reopen after the close (t6), and one never cached.
        cache
            .cache_pull_request_read(pull_request(2, PullRequestState::Open, "t6"))
            .unwrap();
        assert_eq!(cached(&cache, 2), (PullRequestState::Open, "t6".into()));
        cache
            .cache_pull_request_read(pull_request(3, PullRequestState::Closed, "t2"))
            .unwrap();
        assert_eq!(cached(&cache, 3), (PullRequestState::Closed, "t2".into()));
    }

    /// A merge here recorded for the session, on a pull request with no
    /// cached row: a lagging read is cached merged, with the finish time.
    #[test]
    fn a_read_never_undoes_a_finish_here_without_a_cached_row() {
        let directory = tempfile::tempdir().unwrap();
        let cache = SharedCache::new(GitHubCache::open(&directory.path().join("cache")).unwrap());
        cache.record_finish(4, PullRequestState::Merged, "t5");
        let copy = cache
            .cache_pull_request_read(pull_request(4, PullRequestState::Open, "t4"))
            .unwrap();
        assert_eq!(copy.state, PullRequestState::Merged);
        assert_eq!(cached(&cache, 4), (PullRequestState::Merged, "t5".into()));
    }
}
