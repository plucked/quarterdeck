use std::collections::HashMap;
use std::time::Duration;

use qd_cache::{PinnedPullRequest, PullRequestListKey};
use qd_github::{
    GitHubClient, PullRequest, PullRequestBranches, PullRequestDiffStats, RepoRef, StackMembership,
    ViewerReview,
};

use super::queue_lists::QueueLists;
use super::refresh_progress::RefreshProgress;
use super::refresh_throttle::RefreshThrottle;
use crate::shared_cache::SharedCache;

/// What GraphQL tells of a listed pull request that the search and issues
/// APIs do not: its branches, the viewer's latest review and its stack membership.
#[derive(Debug, Clone, Default)]
pub struct ListedDetails {
    pub branches: Option<PullRequestBranches>,
    pub viewer_review: Option<ViewerReview>,
    pub stack: Option<StackMembership>,
    pub diff_stats: Option<PullRequestDiffStats>,
}

/// Listed details by repository and pull request number.
pub type DetailsByNumber = HashMap<(RepoRef, u64), ListedDetails>;

/// The viewer's own lists as a refresh fetched them (the first part of a
/// refresh), with their branches and stacks filled in, and the details for others'.
pub struct OwnLists {
    pub authored: Vec<PullRequest>,
    pub review_requested: Vec<PullRequest>,
    pub reviewed: Vec<PullRequest>,
    pub details: DetailsByNumber,
    /// Why the details could not be read, when they could not (the lists keep the last known ones).
    pub details_error: Option<String>,
}

/// Others' pull requests as a refresh fetched them (its second part).
pub struct FetchedOthers {
    pub pull_requests: Vec<PullRequest>,
    /// Where each repository's next sync starts.
    pub synced_until: HashMap<RepoRef, String>,
    /// Why others' pull requests could not be read, when they could not
    /// (the repositories that failed keep the last known ones).
    pub error: Option<String>,
    /// Whether GitHub throttled the fetch, and the wait it named.
    pub throttle: RefreshThrottle,
}

/// What a refresh starts from besides the client: the watched repositories
/// and what is known already, kept when part of the refresh fails.
pub struct RefreshInput {
    pub watched: Vec<RepoRef>,
    pub known_details: DetailsByNumber,
    pub known_others: Vec<PullRequest>,
    /// Where each repository's last sync this session ended.
    pub others_synced_until: HashMap<RepoRef, String>,
}

/// The cached lists, read at startup (the opened ones too), and the
/// pinned ones of `pins` from their cached rows: a pin whose row is gone or
/// no longer reads keeps its place as a placeholder (reported on stderr
/// when unreadable), so restoring the pins never fails.
pub fn read_cached_lists(
    cache: &SharedCache,
    pins: &[PinnedPullRequest],
) -> anyhow::Result<QueueLists> {
    let cache = cache.lock();
    let mut lists = QueueLists {
        authored: cache.list(PullRequestListKey::AUTHORED)?,
        review_requested: cache.list(PullRequestListKey::REVIEW_REQUESTED)?,
        reviewed: cache.list(PullRequestListKey::REVIEWED)?,
        others: cache.list(PullRequestListKey::OTHERS)?,
        opened: cache.list(PullRequestListKey::OPENED)?,
        ..QueueLists::default()
    };
    lists.restore_pinned(pins, |pin| {
        cache.pull_request(pin.id).unwrap_or_else(|error| {
            eprintln!(
                "pinned pull request #{}: cached row unreadable: {error:#}",
                pin.number
            );
            None
        })
    });
    Ok(lists)
}

/// The branches and stack memberships the lists know now, kept when GraphQL fails.
pub fn known_details(lists: &QueueLists) -> DetailsByNumber {
    lists
        .iter()
        .map(|pull_request| {
            let details = ListedDetails {
                branches: pull_request.branches.clone(),
                viewer_review: pull_request.viewer_review,
                stack: pull_request.stack.clone(),
                diff_stats: pull_request.diff_stats,
            };
            ((pull_request.repo.clone(), pull_request.number), details)
        })
        .collect()
}

/// Pages through the viewer's three searches and looks up the returned PRs by
/// number in each repository. Failed metadata batches retain known values.
///
////// Blocking: runs on the background executor.
pub fn fetch_own_lists(
    client: &GitHubClient,
    cache: &SharedCache,
    known_details: DetailsByNumber,
    progress: &RefreshProgress,
) -> anyhow::Result<OwnLists> {
    // Overlapping searches need just one metadata lookup per pull request.
    let mut authored = client.authored()?;
    progress.complete(1);
    let mut review_requested = client.review_requested()?;
    progress.complete(1);
    let mut reviewed = client.reviewed_by_viewer()?;
    progress.complete(1);
    let mut by_repo: HashMap<RepoRef, HashMap<u64, PullRequest>> = HashMap::new();
    for pr in authored.iter().chain(&review_requested).chain(&reviewed) {
        by_repo
            .entry(pr.repo.clone())
            .or_default()
            .insert(pr.number, pr.clone());
    }
    let mut details = known_details;
    let mut details_error = None;
    for (repo, prs) in by_repo {
        let mut prs: Vec<_> = prs.into_values().collect();
        if let Err(error) = client.fill_missing_branches_with_progress(&repo, &mut prs, &mut |step| {
            progress.record(step);
        }) {
            details_error = Some(error.to_string());
        }
        for pr in prs.into_iter().filter(|pr| pr.branches.is_some()) {
            let key = (repo.clone(), pr.number);
            let carried_diff_stats = details
                .get(&key)
                .and_then(|previous| carried_stats(previous, pr.branches.as_ref()));
            details.insert(
                key,
                ListedDetails {
                    branches: pr.branches,
                    viewer_review: pr.viewer_review,
                    stack: pr.stack,
                    diff_stats: pr.diff_stats.or(carried_diff_stats),
                },
            );
        }
    }
    fill_details(&mut authored, &details);
    fill_details(&mut review_requested, &details);
    fill_details(&mut reviewed, &details);

    // Cache them before showing them.
    let mut cache = cache.lock();
    cache.replace_list(PullRequestListKey::AUTHORED, &authored)?;
    cache.replace_list(PullRequestListKey::REVIEW_REQUESTED, &review_requested)?;
    cache.replace_list(PullRequestListKey::REVIEWED, &reviewed)?;
    Ok(OwnLists {
        authored,
        review_requested,
        reviewed,
        details,
        details_error,
    })
}

/// Keeps `previous.diff_stats` when `current` points at the same git diff
/// revision (same `head_sha` and `base_sha`), avoiding redundant GraphQL diff
/// stats lookups on unchanged pull requests.
fn carried_stats(
    previous: &ListedDetails,
    current_branches: Option<&PullRequestBranches>,
) -> Option<PullRequestDiffStats> {
    let stats = previous.diff_stats?;
    let prev_rev = previous.branches.as_ref()?.revision.as_ref()?;
    let curr_rev = current_branches?.revision.as_ref()?;
    (prev_rev == curr_rev).then_some(stats)
}

/// Sets each of `pull_requests`' branches, viewer review and stack
/// membership from `details` (no membership for a standalone one).
fn fill_details(pull_requests: &mut [PullRequest], details: &DetailsByNumber) {
    for pull_request in pull_requests {
        let found = details
            .get(&(pull_request.repo.clone(), pull_request.number))
            .cloned()
            .unwrap_or_default();
        pull_request.branches = found.branches;
        pull_request.viewer_review = found.viewer_review;
        pull_request.stack = found.stack;
        pull_request.diff_stats = found.diff_stats;
    }
}

/// Applies known stack membership to an overlapping queue row.
pub fn fill_stacks(pull_requests: &mut [PullRequest], details: &DetailsByNumber) {
    for pull_request in pull_requests {
        if let Some(found) = details.get(&(pull_request.repo.clone(), pull_request.number))
            && found.branches.is_some()
        {
            pull_request.stack.clone_from(&found.stack);
        }
    }
}

/// Others' pull requests brought up to date ([`fetch_others`]) with the
/// stack memberships in `details`, cached as the Others list; then cached
/// data unused within `ttl` is removed.
///
/// Blocking: runs on the background executor.
pub fn fetch_and_cache_others(
    client: &GitHubClient,
    cache: &SharedCache,
    input: &RefreshInput,
    ttl: Duration,
    progress: &RefreshProgress,
) -> anyhow::Result<FetchedOthers> {
    // Others' pull requests, with their stacks filled in.
    let fetched = fetch_others(
        client,
        &input.watched,
        &input.known_others,
        &input.others_synced_until,
        progress,
    );

    // Cache them, then drop what has not been used within the TTL.
    let mut cache = cache.lock();
    cache.replace_list(PullRequestListKey::OTHERS, &fetched.pull_requests)?;
    cache.delete_expired(ttl)?;
    Ok(fetched)
}

/// Others' open pull requests in `watched`, each repository brought up to
/// date from what `known` has of it and where its last sync ended
/// (`synced_until`), most recently updated first. A repository that fails
/// keeps what was known of it, and the first failure is returned to show;
/// once GitHub refuses requests (rate limit, slow down), the rest are not
/// asked and keep what was known too.
///
/// Blocking: runs on the background executor.
fn fetch_others(
    client: &GitHubClient,
    watched: &[RepoRef],
    known: &[PullRequest],
    synced_until: &HashMap<RepoRef, String>,
    progress: &RefreshProgress,
) -> FetchedOthers {
    let known_of = |repo: &RepoRef| -> Vec<PullRequest> {
        known
            .iter()
            .filter(|pull_request| &pull_request.repo == repo)
            .cloned()
            .collect()
    };
    let mut fetched = FetchedOthers {
        pull_requests: Vec::new(),
        synced_until: HashMap::new(),
        error: None,
        throttle: RefreshThrottle::NotThrottled,
    };
    if watched.is_empty() {
        return fetched;
    }

    // Whose pull requests to leave out: the viewer's (asked once per session).
    let viewer_login = match client.viewer_login() {
        Ok(login) => login,
        Err(error) => {
            fetched.pull_requests = known.to_vec();
            fetched.synced_until.clone_from(synced_until);
            fetched.throttle = RefreshThrottle::of(&error);
            fetched.error = Some(format!("{error:#}"));
            return fetched;
        }
    };

    // Each repository on its own, so one failure keeps the others current.
    let mut is_throttled = false;
    for repo in watched {
        let known = known_of(repo);
        let last_synced = synced_until.get(repo);
        let mut reported_step = false;
        let result = (!is_throttled).then(|| {
            client.other_pull_requests_with_progress(
                repo,
                &known,
                last_synced.map(String::as_str),
                &viewer_login,
                &mut |step| {
                    reported_step = true;
                    progress.record(step);
                },
            )
        });
        if !reported_step {
            progress.complete(1);
        }
        match result {
            Some(Ok(update)) => {
                fetched.pull_requests.extend(update.pull_requests);
                if let Some(until) = update.synced_until {
                    fetched.synced_until.insert(repo.clone(), until);
                }
            }
            Some(Err(error)) => {
                is_throttled = error.is_throttled();
                fetched.throttle = fetched.throttle.or(RefreshThrottle::of(&error));
                fetched
                    .error
                    .get_or_insert_with(|| format!("{}: {error:#}", repo.full_name()));
                keep_known(&mut fetched, repo, known, last_synced);
            }
            None => keep_known(&mut fetched, repo, known, last_synced),
        }
    }
    fetched
        .pull_requests
        .sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
    fetched
}

/// Keeps what was known of `repo` (its pull requests and where its last
/// sync ended) in `fetched`, when it could not be brought up to date.
fn keep_known(
    fetched: &mut FetchedOthers,
    repo: &RepoRef,
    known: Vec<PullRequest>,
    last_synced: Option<&String>,
) {
    fetched.pull_requests.extend(known);
    if let Some(until) = last_synced {
        fetched.synced_until.insert(repo.clone(), until.clone());
    }
}
