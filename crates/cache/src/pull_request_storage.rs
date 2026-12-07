use std::collections::HashMap;

use anyhow::Result;
use qd_github::{
    Label, ListingDecision, PullRequest, PullRequestBranches, PullRequestDiffStats,
    PullRequestState, RepoRef, ReportedState, StackMembership, User,
};
use rusqlite::{OptionalExtension, Row, Transaction, params};

use crate::cached_statements::execute_cached;
use crate::github_enum_sql_text::{
    pull_request_state_as_sql_text, pull_request_state_from_sql_text, viewer_review_as_sql_text,
    viewer_review_from_sql_text,
};
use crate::sql_integers::{read_u64, sql_integer};
use crate::unix_now::unix_now;
use crate::{GitHubCache, PullRequestListKey};

/// Where a pull request row being written comes from, which decides
/// whether its state replaces the stored one.
#[derive(Clone, Copy)]
enum RowSource {
    /// A list (the search index, the Others sync): it never undoes a stored
    /// merge, nor a close unless its `updated_at` is newer
    /// ([`ReportedState::after_listing`]).
    List,
    /// A read of that pull request itself: its state is stored as it is.
    DirectRead,
}

/// The state a pull request row is written with, and the `updated_at`
/// that goes with it (a kept state keeps its own).
struct WrittenState {
    state: PullRequestState,
    updated_at: String,
}

/// The columns [`pull_request_from_row`] reads, in order, from `pull_requests p`.
const PULL_REQUEST_COLUMNS: &str = "p.id, p.repo_owner, p.repo_name, p.number, p.title, p.body,
    p.author_login, p.author_avatar_url, p.html_url, p.draft, p.created_at, p.updated_at,
    p.stack_number, p.stack_position, p.stack_size, p.stack_base_ref, p.head_ref, p.base_ref, p.viewer_review, p.head_repository, p.default_branch, p.head_oid, p.base_oid,
    p.state, p.additions, p.deletions, p.changed_files";

impl GitHubCache {
    /// Replaces the members of a list with `pull_requests`, in that order,
    /// upserting the pull requests themselves; a list never turns a stored
    /// merged (or, unless newer, closed) pull request open again.
    pub fn replace_list(
        &mut self,
        list_key: PullRequestListKey,
        pull_requests: &[PullRequest],
    ) -> Result<()> {
        let fetched_at = unix_now();
        let transaction = self.connection_mut().transaction()?;

        // Drop the old membership; the pull request rows stay for other lists.
        transaction.execute(
            "DELETE FROM pr_lists WHERE list_key = ?1",
            [list_key.as_str()],
        )?;

        // Upsert each pull request and record its position in the list.
        for (position, pull_request) in pull_requests.iter().enumerate() {
            let id = upsert_pull_request(&transaction, pull_request, fetched_at, RowSource::List)?;
            execute_cached(
                &transaction,
                "INSERT INTO pr_lists (list_key, pr_id, position) VALUES (?1, ?2, ?3)",
                params![list_key.as_str(), id, i64::try_from(position)?],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Stores one pull request as read directly (a stack layer opened from
    /// the stack map, one opened by number), so a relaunch can show it
    /// again; its state replaces the stored one as is, so a caller whose
    /// read may answer after a merge or close recorded on the row
    /// (`set_finished_state`) decides the state against the row first.
    pub fn put_pull_request(&mut self, pull_request: &PullRequest) -> Result<()> {
        let transaction = self.connection_mut().transaction()?;
        upsert_pull_request(
            &transaction,
            pull_request,
            unix_now(),
            RowSource::DirectRead,
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Records that pull request `id` (if cached) was merged or closed here,
    /// at `finished_at`: its `state` and `updated_at`, a direct record like
    /// `put_pull_request`'s, so a lagging list copy older than that keeps
    /// it. A pull request not cached is left alone.
    pub fn set_finished_state(
        &mut self,
        id: u64,
        state: PullRequestState,
        finished_at: &str,
    ) -> Result<()> {
        execute_cached(
            self.connection(),
            "UPDATE pull_requests SET state = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                pull_request_state_as_sql_text(state),
                finished_at,
                sql_integer(id)?
            ],
        )?;
        Ok(())
    }

    /// Records diff size summary (`additions`, `deletions`, `changed_files`) on
    /// cached pull request `id`. A pull request not cached is left alone.
    pub fn set_diff_stats(&mut self, id: u64, stats: PullRequestDiffStats) -> Result<()> {
        execute_cached(
            self.connection(),
            "UPDATE pull_requests SET additions = ?1, deletions = ?2, changed_files = ?3 WHERE id = ?4",
            params![
                sql_integer(stats.additions)?,
                sql_integer(stats.deletions)?,
                sql_integer(stats.changed_files)?,
                sql_integer(id)?,
            ],
        )?;
        Ok(())
    }

    /// Diff size summaries aggregated from cached `pr_files`, keyed by pull
    /// request id, so previously opened PRs have immediate stats at startup.
    pub fn cached_file_diff_stats(&self) -> Result<HashMap<u64, PullRequestDiffStats>> {
        let mut statement = self.connection().prepare(
            "SELECT pr_id, SUM(additions), SUM(deletions), COUNT(*)
             FROM pr_files
             GROUP BY pr_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                read_u64(row, 0)?,
                PullRequestDiffStats {
                    additions: read_u64(row, 1)?,
                    deletions: read_u64(row, 2)?,
                    changed_files: read_u64(row, 3)?,
                },
            ))
        })?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(Into::into)
    }

    /// The cached pull request with GitHub id `id`, in a list or not.
    pub fn pull_request(&self, id: u64) -> Result<Option<PullRequest>> {
        let mut statement = self.connection().prepare(&format!(
            "SELECT {PULL_REQUEST_COLUMNS} FROM pull_requests p WHERE p.id = ?1"
        ))?;
        let mut rows = statement.query_map([sql_integer(id)?], pull_request_from_row)?;
        let Some(mut pull_request) = rows.next().transpose()? else {
            return Ok(None);
        };
        pull_request.labels = self.labels_of(pull_request.id)?;
        Ok(Some(pull_request))
    }

    /// The cached pull request `number` of `repo`, in a list or not (search
    /// and pulls ids differ, numbers agree).
    pub fn pull_request_by_number(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Result<Option<PullRequest>> {
        let mut statement = self.connection().prepare_cached(&format!(
            "SELECT {PULL_REQUEST_COLUMNS} FROM pull_requests p
             WHERE p.repo_owner = ?1 AND p.repo_name = ?2 AND p.number = ?3"
        ))?;
        let mut rows = statement.query_map(
            params![repo.owner, repo.name, sql_integer(number)?],
            pull_request_from_row,
        )?;
        let Some(mut pull_request) = rows.next().transpose()? else {
            return Ok(None);
        };
        pull_request.labels = self.labels_of(pull_request.id)?;
        Ok(Some(pull_request))
    }

    /// The pull requests of a list, in stored order.
    pub fn list(&self, list_key: PullRequestListKey) -> Result<Vec<PullRequest>> {
        let mut statement = self.connection().prepare(&format!(
            "SELECT {PULL_REQUEST_COLUMNS}
             FROM pr_lists l
             JOIN pull_requests p ON p.id = l.pr_id
             WHERE l.list_key = ?1 ORDER BY l.position"
        ))?;
        let rows = statement.query_map([list_key.as_str()], pull_request_from_row)?;
        let mut pull_requests = rows.collect::<rusqlite::Result<Vec<_>>>()?;

        // Every member's labels in one query, not one per pull request.
        let mut labels = self.labels_of_list(list_key)?;
        for pull_request in &mut pull_requests {
            pull_request.labels = labels.remove(&pull_request.id).unwrap_or_default();
        }
        Ok(pull_requests)
    }

    /// The stored labels of every pull request in a list, by pull request
    /// id, each in GitHub's order.
    fn labels_of_list(&self, list_key: PullRequestListKey) -> Result<HashMap<u64, Vec<Label>>> {
        let mut statement = self.connection().prepare_cached(
            "SELECT b.pr_id, b.name, b.color FROM pr_labels b
             JOIN pr_lists l ON l.pr_id = b.pr_id
             WHERE l.list_key = ?1 ORDER BY b.pr_id, b.position",
        )?;
        let rows = statement.query_map([list_key.as_str()], |row| {
            Ok((
                read_u64(row, 0)?,
                Label {
                    name: row.get(1)?,
                    color: row.get(2)?,
                },
            ))
        })?;
        let mut labels: HashMap<u64, Vec<Label>> = HashMap::new();
        for row in rows {
            let (id, label) = row?;
            labels.entry(id).or_default().push(label);
        }
        Ok(labels)
    }

    /// The stored labels of pull request `id`, in GitHub's order.
    fn labels_of(&self, id: u64) -> Result<Vec<Label>> {
        let mut statement = self.connection().prepare_cached(
            "SELECT name, color FROM pr_labels WHERE pr_id = ?1 ORDER BY position",
        )?;
        let labels = statement
            .query_map([sql_integer(id)?], |row| {
                Ok(Label {
                    name: row.get(0)?,
                    color: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(labels)
    }
}

/// Inserts or updates one pull request row, its state as `source` allows;
/// returns its id as stored.
fn upsert_pull_request(
    transaction: &Transaction<'_>,
    pull_request: &PullRequest,
    fetched_at: i64,
    source: RowSource,
) -> Result<i64> {
    let id = sql_integer(pull_request.id)?;
    let written = match source {
        RowSource::DirectRead => WrittenState {
            state: pull_request.state,
            updated_at: pull_request.updated_at.clone(),
        },
        RowSource::List => state_after_listing(transaction, pull_request, id)?,
    };
    upsert_pull_request_row(transaction, pull_request, &written, id, fetched_at)?;

    // Its labels replace the ones stored before.
    execute_cached(transaction, "DELETE FROM pr_labels WHERE pr_id = ?1", [id])?;
    for (position, label) in pull_request.labels.iter().enumerate() {
        execute_cached(
            transaction,
            "INSERT INTO pr_labels (pr_id, position, name, color) VALUES (?1, ?2, ?3, ?4)",
            params![id, i64::try_from(position)?, label.name, label.color],
        )?;
    }
    Ok(id)
}

/// The state (and `updated_at`) to store for `pull_request` (row `id`) as
/// a list brought it: the stored ones when [`ReportedState::after_listing`]
/// keeps them, else the list's (also when none is stored, or it no longer
/// reads).
fn state_after_listing(
    transaction: &Transaction<'_>,
    pull_request: &PullRequest,
    id: i64,
) -> Result<WrittenState> {
    let mut statement =
        transaction.prepare_cached("SELECT state, updated_at FROM pull_requests WHERE id = ?1")?;
    let stored = statement
        .query_row([id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .optional()?;
    let listed = WrittenState {
        state: pull_request.state,
        updated_at: pull_request.updated_at.clone(),
    };
    let Some((stored_state, stored_updated_at)) = stored else {
        return Ok(listed);
    };
    let Some(stored_state) = pull_request_state_from_sql_text(&stored_state) else {
        return Ok(listed);
    };
    let known = ReportedState {
        state: stored_state,
        updated_at: &stored_updated_at,
    };
    Ok(
        match ReportedState::after_listing(known, ReportedState::of(pull_request)) {
            ListingDecision::TakeListed => listed,
            ListingDecision::KeepKnown => WrittenState {
                state: stored_state,
                updated_at: stored_updated_at,
            },
        },
    )
}

/// Inserts or updates the `pull_requests` row of `pull_request`, with the
/// `written` state and `updated_at`.
fn upsert_pull_request_row(
    transaction: &Transaction<'_>,
    pull_request: &PullRequest,
    written: &WrittenState,
    id: i64,
    fetched_at: i64,
) -> Result<()> {
    let stack = pull_request.stack.as_ref();
    let branches = pull_request.branches.as_ref();
    let diff_stats = pull_request.diff_stats;
    execute_cached(
        transaction,
        "INSERT INTO pull_requests (
            id, repo_owner, repo_name, number, title, body, author_login,
            author_avatar_url, html_url, draft, created_at, updated_at, fetched_at,
            stack_number, stack_position, stack_size, stack_base_ref, head_ref, base_ref,
            viewer_review, head_repository, default_branch, head_oid, base_oid, state,
            additions, deletions, changed_files)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28)
         ON CONFLICT (id) DO UPDATE SET
            repo_owner        = excluded.repo_owner,
            repo_name         = excluded.repo_name,
            number            = excluded.number,
            title             = excluded.title,
            body              = excluded.body,
            author_login      = excluded.author_login,
            author_avatar_url = excluded.author_avatar_url,
            html_url          = excluded.html_url,
            draft             = excluded.draft,
            created_at        = excluded.created_at,
            updated_at        = excluded.updated_at,
            fetched_at        = excluded.fetched_at,
            stack_number      = excluded.stack_number,
            stack_position    = excluded.stack_position,
            stack_size        = excluded.stack_size,
            stack_base_ref    = excluded.stack_base_ref,
            head_ref          = excluded.head_ref,
            base_ref          = excluded.base_ref,
            viewer_review     = excluded.viewer_review,
            head_repository = excluded.head_repository,
            default_branch = excluded.default_branch,
            head_oid = excluded.head_oid,
            base_oid = excluded.base_oid,
            state = excluded.state,
            additions = excluded.additions,
            deletions = excluded.deletions,
            changed_files = excluded.changed_files",
        params![
            id,
            pull_request.repo.owner,
            pull_request.repo.name,
            sql_integer(pull_request.number)?,
            pull_request.title,
            pull_request.body,
            pull_request.author.login,
            pull_request.author.avatar_url,
            pull_request.html_url,
            pull_request.draft,
            pull_request.created_at,
            written.updated_at,
            fetched_at,
            stack.map(|stack| sql_integer(stack.number)).transpose()?,
            stack.map(|stack| sql_integer(stack.position)).transpose()?,
            stack.map(|stack| sql_integer(stack.size)).transpose()?,
            stack.map(|stack| stack.base_ref.as_str()),
            branches.map(|branches| branches.head_ref.as_str()),
            branches.map(|branches| branches.base_ref.as_str()),
            pull_request.viewer_review.map(viewer_review_as_sql_text),
            branches.and_then(|branch| branch.head_repository.as_deref()),
            branches.and_then(|branch| branch.default_branch.as_deref()),
            branches
                .and_then(|branch| branch.revision.as_ref())
                .map(|rev| &rev.head_sha),
            branches
                .and_then(|branch| branch.revision.as_ref())
                .map(|rev| &rev.base_sha),
            pull_request_state_as_sql_text(written.state),
            diff_stats.map(|stats| sql_integer(stats.additions)).transpose()?,
            diff_stats.map(|stats| sql_integer(stats.deletions)).transpose()?,
            diff_stats.map(|stats| sql_integer(stats.changed_files)).transpose()?,
        ],
    )?;
    Ok(())
}

/// Reads a pull request from a row of [`PULL_REQUEST_COLUMNS`].
fn pull_request_from_row(row: &Row<'_>) -> rusqlite::Result<PullRequest> {
    Ok(PullRequest {
        id: read_u64(row, 0)?,
        repo: RepoRef {
            owner: row.get(1)?,
            name: row.get(2)?,
        },
        number: read_u64(row, 3)?,
        title: row.get(4)?,
        body: row.get(5)?,
        author: User {
            login: row.get(6)?,
            avatar_url: row.get(7)?,
        },
        html_url: row.get(8)?,
        draft: row.get(9)?,
        state: pull_request_state_from_row(row)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        // Read from `pr_labels` by the caller.
        labels: Vec::new(),
        stack: stack_membership_from_row(row)?,
        branches: branches_from_row(row)?,
        // A value this version does not know reads as no review.
        viewer_review: row
            .get::<_, Option<String>>(18)?
            .as_deref()
            .and_then(viewer_review_from_sql_text),
        diff_stats: diff_stats_from_row(row)?,
    })
}

/// The diff size summary columns of a pull request row; `None` unless all three are set.
fn diff_stats_from_row(row: &Row<'_>) -> rusqlite::Result<Option<PullRequestDiffStats>> {
    let additions: Option<i64> = row.get(24)?;
    let deletions: Option<i64> = row.get(25)?;
    let changed_files: Option<i64> = row.get(26)?;
    let (Some(_), Some(_), Some(_)) = (additions, deletions, changed_files) else {
        return Ok(None);
    };
    Ok(Some(PullRequestDiffStats {
        additions: read_u64(row, 24)?,
        deletions: read_u64(row, 25)?,
        changed_files: read_u64(row, 26)?,
    }))
}

/// The state column of a pull request row (its CHECK admits only the
/// values [`pull_request_state_as_sql_text`] writes).
fn pull_request_state_from_row(row: &Row<'_>) -> rusqlite::Result<qd_github::PullRequestState> {
    let text: String = row.get(23)?;
    pull_request_state_from_sql_text(&text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            23,
            rusqlite::types::Type::Text,
            format!("unknown pull request state {text:?}").into(),
        )
    })
}

/// The branch columns of a pull request row; `None` unless both are set.
fn branches_from_row(row: &Row<'_>) -> rusqlite::Result<Option<PullRequestBranches>> {
    let head_ref: Option<String> = row.get(16)?;
    let base_ref: Option<String> = row.get(17)?;
    let Some((head_ref, base_ref)) = head_ref.zip(base_ref) else {
        return Ok(None);
    };
    let head_sha: Option<String> = row.get(21)?;
    Ok(Some(PullRequestBranches {
        head_ref,
        base_ref,
        head_repository: row.get(19)?,
        default_branch: row.get(20)?,
        revision: head_sha
            .zip(row.get(22)?)
            .map(|(head_sha, base_sha)| qd_github::PullRequestRevision { head_sha, base_sha }),
    }))
}

/// The stack columns of a pull request row; `None` unless all are set.
fn stack_membership_from_row(row: &Row<'_>) -> rusqlite::Result<Option<StackMembership>> {
    let number: Option<i64> = row.get(12)?;
    let base_ref: Option<String> = row.get(15)?;
    let (Some(_), Some(base_ref)) = (number, base_ref) else {
        return Ok(None);
    };
    Ok(Some(StackMembership {
        number: read_u64(row, 12)?,
        position: read_u64(row, 13)?,
        size: read_u64(row, 14)?,
        base_ref,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_pull_requests::sample_pull_request;

    const LIST: PullRequestListKey = PullRequestListKey::REVIEW_REQUESTED;

    /// A list replacement keeps the new order and drops members not in it.
    #[test]
    fn replace_list_keeps_order_and_drops_old_members() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        cache
            .replace_list(
                LIST,
                &[sample_pull_request(1, "t"), sample_pull_request(2, "t")],
            )
            .unwrap();
        cache
            .replace_list(
                LIST,
                &[sample_pull_request(3, "t"), sample_pull_request(1, "t2")],
            )
            .unwrap();
        let listed = cache.list(LIST).unwrap();
        let ids: Vec<_> = listed.iter().map(|listed| listed.id).collect();
        assert_eq!(ids, [3, 1]);
        assert_eq!(listed[1].updated_at, "t2");
    }

    /// A list's pull requests come back with their own labels, in order.
    #[test]
    fn list_reads_each_pull_requests_labels() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        let label = |name: &str| Label {
            name: name.into(),
            color: "ffffff".into(),
        };
        let mut first = sample_pull_request(1, "t");
        first.labels = vec![label("bug"), label("ui")];
        let second = sample_pull_request(2, "t");
        cache.replace_list(LIST, &[first, second]).unwrap();

        let listed = cache.list(LIST).unwrap();
        assert_eq!(listed[0].labels, [label("bug"), label("ui")]);
        assert_eq!(listed[1].labels, Vec::<Label>::new());
    }

    /// Every field of a pull request survives a list replacement and read.
    #[test]
    fn pull_request_fields_round_trip() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        let mut stored = sample_pull_request(7, "t");
        stored.body = Some("Description".into());
        stored.draft = true;
        stored.html_url = "https://github.com/a/b/pull/7".into();
        stored.stack = Some(StackMembership {
            number: 3,
            position: 2,
            size: 4,
            base_ref: "main".into(),
        });
        stored.branches = Some(PullRequestBranches {
            head_ref: "feat/x".into(),
            base_ref: "main".into(),
            head_repository: Some("octo/fork".into()),
            default_branch: Some("trunk".into()),
            revision: Some(qd_github::PullRequestRevision {
                head_sha: "head".into(),
                base_sha: "base".into(),
            }),
        });
        stored.viewer_review = Some(qd_github::ViewerReview::ChangesRequested);
        stored.diff_stats = Some(PullRequestDiffStats {
            additions: 312,
            deletions: 48,
            changed_files: 8,
        });
        stored.state = qd_github::PullRequestState::Merged;
        cache
            .replace_list(LIST, std::slice::from_ref(&stored))
            .unwrap();
        assert_eq!(cache.list(LIST).unwrap(), [stored.clone()]);
        assert_eq!(cache.pull_request(stored.id).unwrap(), Some(stored));
    }

    /// A list still showing a pull request merged (or closed) here open, as
    /// GitHub's lagging search index does, keeps it merged (or closed); a
    /// newer list copy reopens a closed one, and a direct read stores what
    /// it says.
    #[test]
    fn a_list_does_not_undo_a_merge_or_a_close() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        let state_of =
            |cache: &GitHubCache, id: u64| cache.pull_request(id).unwrap().unwrap().state;

        // Merged and closed here (direct writes), then a lagging list says open.
        let mut merged = sample_pull_request(1, "t2");
        merged.state = qd_github::PullRequestState::Merged;
        let mut closed = sample_pull_request(2, "t2");
        closed.state = qd_github::PullRequestState::Closed;
        cache.put_pull_request(&merged).unwrap();
        cache.put_pull_request(&closed).unwrap();
        cache
            .replace_list(
                LIST,
                &[sample_pull_request(1, "t3"), sample_pull_request(2, "t2")],
            )
            .unwrap();
        assert_eq!(state_of(&cache, 1), qd_github::PullRequestState::Merged);
        assert_eq!(state_of(&cache, 2), qd_github::PullRequestState::Closed);
        assert_eq!(
            cache.list(LIST).unwrap()[0].state,
            qd_github::PullRequestState::Merged
        );

        // The kept state keeps its own `updated_at`, so a lagging copy stays older.
        assert_eq!(cache.pull_request(2).unwrap().unwrap().updated_at, "t2");
        assert_eq!(cache.pull_request(1).unwrap().unwrap().updated_at, "t2");

        // A newer list copy reopens the closed one; a direct read may too.
        cache
            .replace_list(LIST, &[sample_pull_request(2, "t3")])
            .unwrap();
        assert_eq!(state_of(&cache, 2), qd_github::PullRequestState::Open);
        cache.put_pull_request(&closed).unwrap();
        cache
            .put_pull_request(&sample_pull_request(2, "t2"))
            .unwrap();
        assert_eq!(state_of(&cache, 2), qd_github::PullRequestState::Open);
    }

    /// A finish recorded by id stamps the cached row, which a lagging list
    /// copy then keeps; an uncached id changes nothing.
    #[test]
    fn a_recorded_finish_survives_a_lagging_list() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        cache
            .replace_list(LIST, &[sample_pull_request(5, "t1")])
            .unwrap();
        cache
            .set_finished_state(5, PullRequestState::Closed, "t3")
            .unwrap();
        cache
            .set_finished_state(6, PullRequestState::Merged, "t3")
            .unwrap();
        cache
            .replace_list(LIST, &[sample_pull_request(5, "t2")])
            .unwrap();
        let cached = cache.pull_request(5).unwrap().unwrap();
        assert_eq!(
            (cached.state, cached.updated_at.as_str()),
            (PullRequestState::Closed, "t3")
        );
        assert!(cache.pull_request(6).unwrap().is_none());
    }

    /// A closed pull request kept on its own reads back closed.
    #[test]
    fn put_pull_request_keeps_its_state() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        let mut stored = sample_pull_request(4, "t");
        stored.state = qd_github::PullRequestState::Closed;
        cache.put_pull_request(&stored).unwrap();
        assert_eq!(
            cache
                .pull_request_by_number(&stored.repo, 4)
                .unwrap()
                .map(|read| read.state),
            Some(qd_github::PullRequestState::Closed)
        );
    }

    /// `set_diff_stats` updates a cached pull request's diff summary in place.
    #[test]
    fn set_diff_stats_updates_cached_row() {
        let mut cache = GitHubCache::open_in_memory().unwrap();
        cache
            .replace_list(LIST, &[sample_pull_request(11, "t")])
            .unwrap();
        assert_eq!(cache.pull_request(11).unwrap().unwrap().diff_stats, None);

        let stats = PullRequestDiffStats {
            additions: 150,
            deletions: 24,
            changed_files: 6,
        };
        cache.set_diff_stats(11, stats).unwrap();
        assert_eq!(
            cache.pull_request(11).unwrap().unwrap().diff_stats,
            Some(stats)
        );
    }
}
