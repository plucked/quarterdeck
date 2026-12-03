use gpui::Task;
use qd_github::{PullRequest, PullRequestState};

use crate::listed_copy::listed_copy;

/// A merge or close done here while a layer opening's fetch ran.
struct FinishedMeanwhile {
    id: u64,
    state: PullRequestState,
    finished_at: String,
}

/// A stack layer being fetched because it is in no list.
pub struct OpeningLayer {
    pub number: u64,
    /// The merges and closes done here while the fetch runs: its answer may
    /// have been asked before them, and a layer in no list and not selected
    /// has no copy in memory that keeps them.
    finished_meanwhile: Vec<FinishedMeanwhile>,
    pub _task: Task<()>,
}

impl OpeningLayer {
    /// The opening of layer `number`, run by `task`, before any finish.
    pub fn new(number: u64, task: Task<()>) -> Self {
        Self {
            number,
            finished_meanwhile: Vec::new(),
            _task: task,
        }
    }

    /// Records that pull request `id` was merged or closed here at
    /// `finished_at` while the fetch runs.
    pub fn record_finish(&mut self, id: u64, state: PullRequestState, finished_at: &str) {
        self.finished_meanwhile.push(FinishedMeanwhile {
            id,
            state,
            finished_at: finished_at.to_owned(),
        });
    }

    /// `fetched` as a merge or close recorded while the fetch ran leaves it
    /// ([`listed_copy`]: never undone, a close only by a newer answer), or
    /// as fetched.
    pub fn after_finishes_meanwhile(&self, fetched: PullRequest) -> PullRequest {
        let Some(finish) = self
            .finished_meanwhile
            .iter()
            .rev()
            .find(|finish| finish.id == fetched.id)
        else {
            return fetched;
        };
        let mut finished = fetched.clone();
        finished.state = finish.state;
        finished.updated_at.clone_from(&finish.finished_at);
        listed_copy(&finished, &fetched)
    }
}
