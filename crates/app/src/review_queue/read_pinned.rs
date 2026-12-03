use qd_github::{GitHubClient, PullRequest, RepoRef};

use super::refresh_throttle::RefreshThrottle;
use crate::distinct_repositories::distinct_repositories;
use crate::shared_cache::SharedCache;

/// What reading the pins again brought: the pull requests read (each with
/// its branches, review and stack, the known ones kept where GraphQL said
/// nothing), whether GitHub throttled, and the first failure.
pub struct PinnedReading {
    pub pull_requests: Vec<PullRequest>,
    pub throttle: RefreshThrottle,
    pub error: Option<String>,
}

/// Reads `targets` (pinned pull requests no fetched list holds, as known)
/// again: each by repository and number (the issue, 1 core request), then
/// the branches, viewer review and stack of those read, one GraphQL
/// request per repository; caches each. A failed read keeps nothing of
/// that pin (its last copy stays); once GitHub refuses requests the rest
/// are not asked. A failed branch lookup keeps the known branches.
///
/// Blocking: runs on the background executor.
pub fn read_pinned(
    client: &GitHubClient,
    cache: &SharedCache,
    targets: &[PullRequest],
) -> PinnedReading {
    let mut reading = PinnedReading {
        pull_requests: Vec::new(),
        throttle: RefreshThrottle::NotThrottled,
        error: None,
    };

    // Each pin's issue, until GitHub asks to wait.
    let mut read: Vec<(PullRequest, &PullRequest)> = Vec::new();
    for known in targets {
        match client.pull_request_by_number(&known.repo, known.number) {
            Ok(pull_request) => read.push((pull_request, known)),
            Err(error) => {
                reading.throttle = reading.throttle.or(RefreshThrottle::of(&error));
                reading.error.get_or_insert_with(|| {
                    format!("{}#{}: {error:#}", known.repo.full_name(), known.number)
                });
                if error.is_throttled() {
                    break;
                }
            }
        }
    }

    // Their branches, review and stack: one lookup per repository (skipped once throttled).
    let repositories: Vec<RepoRef> =
        distinct_repositories(read.iter().map(|(pull_request, _)| &pull_request.repo))
            .into_iter()
            .cloned()
            .collect();
    for repo in repositories {
        let mut of_repo: Vec<PullRequest> = read
            .iter()
            .filter(|(pull_request, _)| pull_request.repo == repo)
            .map(|(pull_request, _)| pull_request.clone())
            .collect();
        if reading.throttle == RefreshThrottle::NotThrottled
            && let Err(error) = client.fill_missing_branches(&repo, &mut of_repo)
        {
            reading.throttle = reading.throttle.or(RefreshThrottle::of(&error));
            reading
                .error
                .get_or_insert_with(|| format!("{}: {error:#}", repo.full_name()));
        }
        for looked_up in of_repo {
            if let Some((pull_request, _)) = read
                .iter_mut()
                .find(|(pull_request, _)| pull_request.id == looked_up.id)
            {
                *pull_request = looked_up;
            }
        }
    }

    // What GraphQL did not tell stays as known; then each is cached.
    for (mut pull_request, known) in read {
        if pull_request.branches.is_none() {
            pull_request.branches.clone_from(&known.branches);
            pull_request.stack.clone_from(&known.stack);
            pull_request.viewer_review = known.viewer_review;
        }
        if let Err(error) = cache.lock().put_pull_request(&pull_request) {
            eprintln!("pinned pull request: not cached: {error:#}");
        }
        reading.pull_requests.push(pull_request);
    }
    reading
}
