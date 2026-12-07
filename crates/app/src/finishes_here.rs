use std::collections::VecDeque;

use qd_github::{PullRequest, PullRequestState};

use crate::listed_copy::listed_copy;

/// How many merges and closes done here a session remembers; past it the
/// oldest is forgotten. A lagging answer trails a finish by seconds to
/// minutes (a fetch in flight, GitHub's search index catching up), and a
/// session sees a handful of merges or closes by hand, so the oldest of a
/// hundred is long past any answer that could undo it; the cached row
/// keeps it after that when it has one.
const MAX_FINISHES_HERE: usize = 100;

/// A merge or close done here: which pull request, its new state and the
/// finish time (its `updated_at` from then on).
#[derive(Debug, Clone, PartialEq, Eq)]
struct FinishHere {
    id: u64,
    state: PullRequestState,
    finished_at: String,
}

/// The merges and closes done here this session, newest last, so a direct
/// read of a pull request (its issue) that was asked before one of them
/// and answers after it never brings the old state back, even when no copy
/// in memory and no cached row holds the finish (a stack layer in no list,
/// whose row the cache's cleanup removed). Not saved: the cached row keeps
/// a finish across launches when there is one.
#[derive(Debug, Default)]
pub struct FinishesHere {
    finishes: VecDeque<FinishHere>,
}

impl FinishesHere {
    /// Records that pull request `id` was merged or closed here at
    /// `finished_at`; a later finish of the same pull request replaces an
    /// earlier one, and past [`MAX_FINISHES_HERE`] the oldest is forgotten.
    pub fn record(&mut self, id: u64, state: PullRequestState, finished_at: &str) {
        self.finishes.retain(|finish| finish.id != id);
        self.finishes.push_back(FinishHere {
            id,
            state,
            finished_at: finished_at.to_owned(),
        });
        if self.finishes.len() > MAX_FINISHES_HERE {
            self.finishes.pop_front();
        }
    }

    /// `read` as a merge or close of it recorded here leaves it, by
    /// [`listed_copy`]: never undoing a merge, nor a close unless the read is
    /// newer (a reopen on GitHub), the kept state with its finish time; as
    /// read when none is recorded.
    pub fn apply(&self, read: PullRequest) -> PullRequest {
        let Some(finish) = self.finishes.iter().find(|finish| finish.id == read.id) else {
            return read;
        };
        let mut finished = read.clone();
        finished.state = finish.state;
        finished.updated_at.clone_from(&finish.finished_at);
        listed_copy(&finished, &read)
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
            title: format!("Gadget {updated_at}"),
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

    /// A lagging read keeps a merge here (with its finish time, the read's
    /// title taken) and a close here; a newer reopen is taken; a pull
    /// request finished nowhere here is as read.
    #[test]
    fn a_read_never_undoes_a_finish_here() {
        let mut finishes = FinishesHere::default();
        finishes.record(1, PullRequestState::Merged, "t5");
        finishes.record(2, PullRequestState::Closed, "t5");

        let merged = finishes.apply(pull_request(1, PullRequestState::Open, "t4"));
        assert_eq!(
            (
                merged.state,
                merged.updated_at.as_str(),
                merged.title.as_str()
            ),
            (PullRequestState::Merged, "t5", "Gadget t4")
        );
        let closed = finishes.apply(pull_request(2, PullRequestState::Open, "t4"));
        assert_eq!(closed.state, PullRequestState::Closed);
        let reopened = pull_request(2, PullRequestState::Open, "t6");
        assert_eq!(finishes.apply(reopened.clone()), reopened);
        let unknown = pull_request(3, PullRequestState::Open, "t1");
        assert_eq!(finishes.apply(unknown.clone()), unknown);
    }

    /// A newer finish of the same pull request replaces the older; past the
    /// bound the oldest finish is forgotten, the newer ones kept.
    #[test]
    fn remembers_the_latest_finishes_up_to_the_bound() {
        let mut finishes = FinishesHere::default();
        finishes.record(1, PullRequestState::Closed, "t1");
        finishes.record(1, PullRequestState::Merged, "t2");
        assert_eq!(finishes.finishes.len(), 1);
        let read = finishes.apply(pull_request(1, PullRequestState::Open, "t1"));
        assert_eq!(read.state, PullRequestState::Merged);

        for id in 2..=u64::try_from(MAX_FINISHES_HERE).unwrap() + 1 {
            finishes.record(id, PullRequestState::Merged, "t3");
        }
        assert_eq!(finishes.finishes.len(), MAX_FINISHES_HERE);
        let forgotten = finishes.apply(pull_request(1, PullRequestState::Open, "t1"));
        assert_eq!(forgotten.state, PullRequestState::Open);
        let kept = finishes.apply(pull_request(2, PullRequestState::Open, "t1"));
        assert_eq!(kept.state, PullRequestState::Merged);
    }
}
