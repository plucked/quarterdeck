use qd_github::PullRequest;

use super::listed_copy::listed_copy;
use crate::shared_cache::SharedCache;

/// Caches `read`, a pull request just read from GitHub (its issue), as the
/// cached row takes it by [`listed_copy`]: a read asked before a merge or
/// close done here was recorded on the row (`set_finished_state`) can
/// answer after it, so it never undoes a cached merge, nor a close unless
/// the read is newer. The row is read and written under one lock, so a
/// finish recorded before or after holds either way. A row that no longer
/// reads is replaced. Returns the copy cached.
///
/// Blocking: runs on the background executor.
pub fn cache_read_copy(cache: &SharedCache, read: PullRequest) -> anyhow::Result<PullRequest> {
    let mut cache = cache.lock();
    // The row as cached, a finish recorded here included.
    let cached = cache.pull_request(read.id).ok().flatten();
    let copy = match cached {
        Some(cached) => listed_copy(&cached, &read),
        None => read,
    };
    cache.put_pull_request(&copy)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use qd_cache::GitHubCache;
    use qd_github::{PullRequestState, RepoRef, User};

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
        {
            let mut cache = cache.lock();
            for id in [1, 2] {
                cache
                    .put_pull_request(&pull_request(id, PullRequestState::Open, "t1"))
                    .unwrap();
            }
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
        let copy = cache_read_copy(&cache, lagging).unwrap();
        assert_eq!(
            (copy.state, copy.title.as_str()),
            (PullRequestState::Merged, "Renamed")
        );
        assert_eq!(cached(&cache, 1), (PullRequestState::Merged, "t5".into()));
        cache_read_copy(&cache, pull_request(2, PullRequestState::Open, "t4")).unwrap();
        assert_eq!(cached(&cache, 2), (PullRequestState::Closed, "t5".into()));

        // A reopen after the close (t6), and one never cached.
        cache_read_copy(&cache, pull_request(2, PullRequestState::Open, "t6")).unwrap();
        assert_eq!(cached(&cache, 2), (PullRequestState::Open, "t6".into()));
        cache_read_copy(&cache, pull_request(3, PullRequestState::Closed, "t2")).unwrap();
        assert_eq!(cached(&cache, 3), (PullRequestState::Closed, "t2".into()));
    }
}
