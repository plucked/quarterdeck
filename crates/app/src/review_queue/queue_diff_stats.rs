use std::collections::{HashMap, HashSet};

use gpui::Context;
use qd_cache::QueueTab;
use qd_github::{PullRequest, PullRequestDiffStats, RepoRef};

use super::ReviewQueue;

/// Pull requests per GraphQL `PullRequestDiffStats` request. Kept small because
/// GitHub computes git diff stats server-side and large monorepos hit the 10s
/// GraphQL gateway timeout around 40–50 PRs per request.
const DIFF_STATS_BATCH_SIZE: usize = 15;
/// Maximum number of Others-tab PRs backfilled automatically so huge repos with
/// 1,000+ others' PRs do not trigger dozens of unnecessary GraphQL requests.
const MAX_OTHERS_BACKFILL: usize = 60;

/// One pull request queued for background diff-stats lookup.
#[derive(Clone)]
struct DiffStatsTarget {
    id: u64,
    repo: RepoRef,
    number: u64,
}

impl ReviewQueue {
    /// Fetches missing `additions` / `deletions` / `changedFiles` in small
    /// background batches, prioritizing the active tab first, and persists each
    /// batch to SQLite so subsequent launches show stats immediately.
    pub(super) fn backfill_diff_stats(&mut self, cx: &mut Context<Self>) {
        let Ok(client) = self.services.github.clone() else {
            return;
        };
        let batches = self.missing_diff_stats_batches();
        if batches.is_empty() {
            self.diff_stats_task = None;
            return;
        }
        let cache = self.services.cache.clone();
        self.diff_stats_task = Some(cx.spawn(async move |queue, cx| {
            for (repo, batch) in batches {
                let numbers: Vec<u64> = batch.iter().map(|t| t.number).collect();
                let batch_client = client.clone();
                let batch_repo = repo.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        batch_client.pull_request_diff_stats(&batch_repo, &numbers)
                    })
                    .await;
                let found = match result {
                    Ok(found) => found,
                    Err(error) => {
                        let throttled = error.is_throttled();
                        eprintln!("diff stats {}: {error:#}", repo.full_name());
                        if throttled {
                            break;
                        }
                        continue;
                    }
                };
                if found.is_empty() {
                    continue;
                }
                let updates: HashMap<u64, PullRequestDiffStats> = batch
                    .iter()
                    .filter_map(|target| Some((target.id, *found.get(&target.number)?)))
                    .collect();
                if updates.is_empty() {
                    continue;
                }
                let cache_for_write = cache.clone();
                let to_persist = updates.clone();
                cx.background_executor()
                    .spawn(async move {
                        let mut guard = cache_for_write.lock();
                        for (id, stats) in to_persist {
                            if let Err(error) = guard.set_diff_stats(id, stats) {
                                eprintln!("diff stats cache write #{id}: {error:#}");
                            }
                        }
                    })
                    .await;
                if queue
                    .update(cx, |queue, cx| queue.apply_diff_stats(&updates, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Merges newly fetched diff stats into memory and redraws the sidebar.
    pub(super) fn apply_diff_stats(
        &mut self,
        updates: &HashMap<u64, PullRequestDiffStats>,
        cx: &mut Context<Self>,
    ) {
        for (&id, &stats) in updates {
            self.loaded_diff_stats.insert(id, stats);
        }
        self.fetched.apply_diff_stats(updates);
        self.lists.apply_diff_stats(updates);
        if let Some(selected) = self.selected.as_mut()
            && let Some(&stats) = updates.get(&selected.id)
        {
            selected.diff_stats = Some(stats);
        }
        cx.notify();
    }

    /// Collects missing diff-stats targets in priority order (active tab first,
    /// then opened/pinned, then remaining viewer lists) grouped into small
    /// per-repository batches.
    fn missing_diff_stats_batches(&self) -> Vec<(RepoRef, Vec<DiffStatsTarget>)> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        let mut push = |pr: &PullRequest| {
            if pr.diff_stats.is_none()
                && !self.loaded_diff_stats.contains_key(&pr.id)
                && seen.insert(pr.id)
            {
                ordered.push(DiffStatsTarget {
                    id: pr.id,
                    repo: pr.repo.clone(),
                    number: pr.number,
                });
            }
        };

        // 1. Active tab's shown PRs first (Others capped so huge repos stay bounded).
        match self.tab() {
            QueueTab::Others => {
                for pr in self.shown_list().iter().take(MAX_OTHERS_BACKFILL) {
                    push(pr);
                }
            }
            QueueTab::Authored | QueueTab::ReviewRequested | QueueTab::Pinned => {
                for pr in self.shown_list() {
                    push(pr);
                }
            }
        }
        for pr in &self.lists.opened {
            push(pr);
        }
        for pr in &self.lists.pinned {
            if !self.lists.is_pin_placeholder(pr.id) {
                push(pr);
            }
        }

        // 2. Remaining viewer-owned lists (authored, review_requested, reviewed).
        for pr in self
            .lists
            .authored
            .iter()
            .chain(&self.lists.review_requested)
            .chain(&self.lists.reviewed)
        {
            push(pr);
        }

        // 3. Context layers inside loaded stacks not present in the viewer's own lists.
        for stack in self.stacks.values() {
            for layer in &stack.layers {
                if !self.loaded_diff_stats.contains_key(&layer.pull_request_id)
                    && seen.insert(layer.pull_request_id)
                {
                    ordered.push(DiffStatsTarget {
                        id: layer.pull_request_id,
                        repo: stack.repo.clone(),
                        number: layer.number,
                    });
                }
            }
        }

        group_into_batches(ordered)
    }
}

/// Groups `targets` by repository in first-seen priority order, chunked to
/// [`DIFF_STATS_BATCH_SIZE`].
fn group_into_batches(targets: Vec<DiffStatsTarget>) -> Vec<(RepoRef, Vec<DiffStatsTarget>)> {
    let mut repo_order: Vec<RepoRef> = Vec::new();
    let mut by_repo: HashMap<RepoRef, Vec<DiffStatsTarget>> = HashMap::new();
    for target in targets {
        if !by_repo.contains_key(&target.repo) {
            repo_order.push(target.repo.clone());
        }
        by_repo.entry(target.repo.clone()).or_default().push(target);
    }
    let mut batches = Vec::new();
    for repo in repo_order {
        if let Some(items) = by_repo.remove(&repo) {
            for chunk in items.chunks(DIFF_STATS_BATCH_SIZE) {
                batches.push((repo.clone(), chunk.to_vec()));
            }
        }
    }
    batches
}
