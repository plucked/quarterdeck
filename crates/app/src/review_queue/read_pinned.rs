use qd_github::{GitHubError, PullRequest, RepoRef};

use super::pinned_pull_request_source::PinnedPullRequestSource;
use super::refresh_throttle::RefreshThrottle;
use crate::distinct_repositories::distinct_repositories;

/// HTTP statuses saying a pull request is not there for this token:
/// deleted or transferred (404 also when access was lost), or gone for good.
const NOT_FOUND: u16 = 404;
const GONE: u16 = 410;

/// What reading the pins again brought: the pull requests read (each with
/// its branches, review and stack, the known ones kept where GraphQL said
/// nothing), the pins GitHub answered 404 or 410 for, whether GitHub
/// throttled, and the first failure.
pub struct PinnedReading {
    pub pull_requests: Vec<PullRequest>,
    /// The ids of the pins GitHub did not find (404 or 410).
    pub not_found: Vec<u64>,
    pub throttle: RefreshThrottle,
    pub error: Option<String>,
}

/// Reads `targets` (pinned pull requests no fetched list holds, as known)
/// again from `source` (GitHub): each by repository and number (the issue, 1 core request), then
/// the branches, viewer review and stack of those read, one GraphQL
/// request per repository. A failed read keeps nothing of that pin (its
/// last copy stays); once GitHub refuses requests the rest are not asked.
/// A failed branch lookup keeps the known branches. Nothing is cached
/// here: the answer may be older than a merge or close done here while it
/// was asked, so the queue decides what it keeps and caches that (as the
/// pinned list, whose write never undoes a known merge or close).
///
/// Blocking: runs on the background executor.
pub fn read_pinned(
    source: &impl PinnedPullRequestSource,
    targets: &[PullRequest],
) -> PinnedReading {
    let mut reading = PinnedReading {
        pull_requests: Vec::new(),
        not_found: Vec::new(),
        throttle: RefreshThrottle::NotThrottled,
        error: None,
    };

    // Each pin's issue, until GitHub asks to wait.
    let mut read: Vec<(PullRequest, &PullRequest)> = Vec::new();
    for known in targets {
        match source.pull_request_by_number(&known.repo, known.number) {
            Ok(pull_request) => read.push((pull_request, known)),
            Err(error) => {
                if is_not_found(&error) {
                    reading.not_found.push(known.id);
                }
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
            && let Err(error) = source.fill_missing_branches(&repo, &mut of_repo)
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

    // What GraphQL did not tell stays as known.
    for (mut pull_request, known) in read {
        if pull_request.branches.is_none() {
            pull_request.branches.clone_from(&known.branches);
            pull_request.stack.clone_from(&known.stack);
            pull_request.viewer_review = known.viewer_review;
            pull_request.diff_stats = known.diff_stats;
        } else if pull_request.diff_stats.is_none() {
            let same_revision = pull_request
                .branches
                .as_ref()
                .and_then(|b| b.revision.as_ref())
                .zip(known.branches.as_ref().and_then(|b| b.revision.as_ref()))
                .is_some_and(|(a, b)| a == b);
            if same_revision {
                pull_request.diff_stats = known.diff_stats;
            }
        }
        reading.pull_requests.push(pull_request);
    }
    reading
}

/// Whether `error` says GitHub does not have the pull request (404, 410):
/// reading it again is unlikely to work. Anything else (network,
/// throttling, a server error) may pass.
fn is_not_found(error: &GitHubError) -> bool {
    matches!(
        error,
        GitHubError::Api {
            status: NOT_FOUND | GONE,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Duration;

    use qd_github::{GitHubError, PullRequestBranches, PullRequestState, User};

    use super::*;

    /// A GitHub that answers each issue with `issue`, each branch lookup
    /// with `branches`, and remembers the numbers asked.
    struct RecordedGitHub {
        issue: fn(u64) -> Result<PullRequest, GitHubError>,
        branches: fn(&mut [PullRequest]) -> Result<(), GitHubError>,
        asked: RefCell<Vec<u64>>,
    }

    impl PinnedPullRequestSource for RecordedGitHub {
        fn pull_request_by_number(
            &self,
            _: &RepoRef,
            number: u64,
        ) -> Result<PullRequest, GitHubError> {
            self.asked.borrow_mut().push(number);
            (self.issue)(number)
        }

        fn fill_missing_branches(
            &self,
            _: &RepoRef,
            pull_requests: &mut [PullRequest],
        ) -> Result<(), GitHubError> {
            (self.branches)(pull_requests)
        }
    }

    /// Pull request `number` of octo/widgets, open, its branches unknown
    /// (as the issues API answers).
    fn issue(number: u64) -> PullRequest {
        PullRequest {
            id: number,
            number,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: format!("Gadget {number}"),
            body: None,
            author: User {
                login: "ana".into(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: PullRequestState::Open,
            created_at: String::new(),
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// Branches from `head` into `main`.
    fn branches(head: &str) -> PullRequestBranches {
        PullRequestBranches {
            head_ref: head.into(),
            base_ref: "main".into(),
            head_repository: Some("octo/widgets".into()),
            default_branch: Some("main".into()),
            revision: None,
        }
    }

    /// Pull request `number` as the queue knows it: with branches `known-{number}`.
    fn known(number: u64) -> PullRequest {
        let mut known = issue(number);
        known.branches = Some(branches(&format!("known-{number}")));
        known
    }

    /// Once GitHub asks to wait, the pins after it are not asked and no
    /// branch lookup runs; the reading holds the schedule as long as
    /// GitHub named, and what was read keeps its known branches.
    #[test]
    fn stops_at_a_throttle_and_holds_for_its_wait() {
        let github = RecordedGitHub {
            issue: |number| match number {
                2 => Err(GitHubError::SlowDown {
                    retry_after_seconds: Some(30),
                }),
                _ => Ok(issue(number)),
            },
            branches: |_| panic!("no branch lookup once throttled"),
            asked: RefCell::new(Vec::new()),
        };
        let reading = read_pinned(&github, &[known(1), known(2), known(3)]);
        assert_eq!(*github.asked.borrow(), [1, 2]);
        assert_eq!(reading.throttle.hold(), Some(Duration::from_secs(30)));
        assert_eq!(reading.pull_requests.len(), 1);
        assert_eq!(reading.pull_requests[0].branches, Some(branches("known-1")));
        assert!(reading.error.unwrap().starts_with("octo/widgets#2: "));
    }

    /// A failed branch lookup keeps the branches known before; a failed
    /// read of one pin (not a throttle) still asks the next.
    #[test]
    fn a_failed_branch_lookup_keeps_the_known_branches() {
        let github = RecordedGitHub {
            issue: |number| match number {
                1 => Err(GitHubError::Api {
                    status: 502,
                    body: String::new(),
                }),
                _ => Ok(issue(number)),
            },
            branches: |_| {
                Err(GitHubError::Api {
                    status: 500,
                    body: String::new(),
                })
            },
            asked: RefCell::new(Vec::new()),
        };
        let reading = read_pinned(&github, &[known(1), known(2)]);
        assert_eq!(*github.asked.borrow(), [1, 2]);
        assert_eq!(reading.throttle, RefreshThrottle::NotThrottled);
        assert_eq!(reading.pull_requests.len(), 1);
        assert_eq!(reading.pull_requests[0].branches, Some(branches("known-2")));
    }

    /// A successful lookup's branches replace the known ones.
    #[test]
    fn a_branch_lookup_brings_the_current_branches() {
        let github = RecordedGitHub {
            issue: |number| Ok(issue(number)),
            branches: |pull_requests| {
                for pull_request in pull_requests {
                    pull_request.branches = Some(branches("current"));
                }
                Ok(())
            },
            asked: RefCell::new(Vec::new()),
        };
        let reading = read_pinned(&github, &[known(4)]);
        assert_eq!(reading.pull_requests[0].branches, Some(branches("current")));
        assert!(reading.error.is_none());
    }

    /// A 404 or 410 marks that pin not found and the next ones are still
    /// asked; a server error is a plain failure.
    #[test]
    fn a_404_or_410_marks_the_pin_not_found() {
        let github = RecordedGitHub {
            issue: |number| match number {
                1 => Err(GitHubError::Api {
                    status: 404,
                    body: String::new(),
                }),
                2 => Err(GitHubError::Api {
                    status: 410,
                    body: String::new(),
                }),
                3 => Err(GitHubError::Api {
                    status: 503,
                    body: String::new(),
                }),
                _ => Ok(issue(number)),
            },
            branches: |_| Ok(()),
            asked: RefCell::new(Vec::new()),
        };
        let reading = read_pinned(&github, &[known(1), known(2), known(3), known(4)]);
        assert_eq!(*github.asked.borrow(), [1, 2, 3, 4]);
        assert_eq!(reading.not_found, [1, 2]);
        assert_eq!(reading.pull_requests.len(), 1);
    }
}
