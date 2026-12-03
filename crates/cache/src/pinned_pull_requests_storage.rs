use anyhow::Result;
use qd_github::RepoRef;
use rusqlite::params;

use crate::sql_integers::{read_u64, sql_integer};
use crate::{PinnedPullRequest, UiStateStore};

impl UiStateStore {
    /// The pinned pull requests, in the order they were pinned.
    pub fn pinned_pull_requests(&self) -> Result<Vec<PinnedPullRequest>> {
        let mut statement = self.connection().prepare(
            "SELECT pr_id, repo_owner, repo_name, number FROM pinned_pull_requests ORDER BY position",
        )?;
        let pins = statement
            .query_map([], |row| {
                Ok(PinnedPullRequest {
                    id: read_u64(row, 0)?,
                    repo: RepoRef {
                        owner: row.get(1)?,
                        name: row.get(2)?,
                    },
                    number: read_u64(row, 3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(pins)
    }

    /// Replaces the pinned pull requests with `pins`, in that order, in one
    /// transaction.
    pub fn put_pinned_pull_requests(&self, pins: &[PinnedPullRequest]) -> Result<()> {
        let transaction = self.connection().unchecked_transaction()?;
        transaction.execute("DELETE FROM pinned_pull_requests", [])?;
        for (position, pin) in pins.iter().enumerate() {
            transaction.execute(
                "INSERT INTO pinned_pull_requests (pr_id, repo_owner, repo_name, number, position)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    sql_integer(pin.id)?,
                    pin.repo.owner,
                    pin.repo.name,
                    sql_integer(pin.number)?,
                    i64::try_from(position)?
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::sample_pull_requests::sample_pull_request;
    use crate::{GitHubCache, PullRequestListKey};

    fn pin(id: u64) -> PinnedPullRequest {
        PinnedPullRequest {
            id,
            repo: RepoRef {
                owner: "a".into(),
                name: "b".into(),
            },
            number: id,
        }
    }

    /// The pins come back in the order they were saved; each save replaces the last.
    #[test]
    fn pins_round_trip_in_order() {
        let store = UiStateStore::open_in_memory().unwrap();
        assert_eq!(store.pinned_pull_requests().unwrap(), Vec::new());
        store
            .put_pinned_pull_requests(&[pin(3), pin(1), pin(2)])
            .unwrap();
        assert_eq!(
            store.pinned_pull_requests().unwrap(),
            [pin(3), pin(1), pin(2)]
        );
        store.put_pinned_pull_requests(&[pin(1)]).unwrap();
        assert_eq!(store.pinned_pull_requests().unwrap(), [pin(1)]);
    }

    /// Pins are user data: clearing the cache and expiring it leave them,
    /// though their cached rows go with the clear.
    #[test]
    fn pins_survive_clearing_and_expiring_the_cache() {
        // Set up: one database holding a pinned pull request's row and its pin.
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("cache.sqlite");
        let store = UiStateStore::open(&path).unwrap();
        let mut cache = GitHubCache::open(&path).unwrap();
        cache
            .replace_list(PullRequestListKey::PINNED, &[sample_pull_request(4, "t")])
            .unwrap();
        store.put_pinned_pull_requests(&[pin(4)]).unwrap();

        // Two days pass with a one-day TTL: expiring keeps both (the row is
        // in the pinned list); clearing drops only the row.
        cache
            .connection()
            .execute(
                "UPDATE pull_requests SET fetched_at = fetched_at - ?1",
                [2 * 24 * 60 * 60],
            )
            .unwrap();
        cache.delete_expired(Duration::from_hours(24)).unwrap();
        assert!(cache.pull_request(4).unwrap().is_some());
        cache.clear().unwrap();
        assert!(cache.pull_request(4).unwrap().is_none());
        assert_eq!(store.pinned_pull_requests().unwrap(), [pin(4)]);
    }
}
