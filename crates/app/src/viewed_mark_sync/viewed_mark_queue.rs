use std::collections::{BTreeMap, HashMap, HashSet};

use qd_github::{MAX_VIEWED_CHANGES_PER_REQUEST, ViewedFileChange, ViewedMark};

use super::marked_pull_request::MarkedPullRequest;
use super::next_send::NextSend;
use super::send_decision::{SendDecision, decide_after_send};
use super::send_outcome::SendOutcome;
use super::viewed_mark_batch::ViewedMarkBatch;

/// The viewed marks waiting to be sent to GitHub, per pull request, and
/// what the sends so far left behind: the node ids learned and, per pull
/// request, why its last marks were not sent. Plain data: the gpui global
/// `ViewedMarkSync` owns one and drives it.
///
/// Each pull request keeps one wish per file, the latest: marking, unmarking
/// and marking a file again sends one mark. Pull requests are sent in the
/// order their first mark arrived; files within one in path order.
///
/// A run lasts from the first chunk taken until [`Self::take_batch`] finds
/// nothing left (the send task then goes idle). An error recorded in a run
/// is not cleared by a later success of that same run: a Reset whose first
/// chunk failed still lost those marks when the other chunks succeed.
#[derive(Debug, Default)]
pub struct ViewedMarkQueue {
    pending: Vec<PendingMarks>,
    /// Node ids known this session, so each pull request is looked up once.
    node_ids: HashMap<MarkedPullRequest, String>,
    /// Throttled sends in a row, whichever pull request they were for:
    /// GitHub throttles the token. Any other outcome resets it.
    throttled_attempts: u32,
    /// Why marks of a pull request were not sent; a success for that pull
    /// request in a later run clears its entry.
    errors: HashMap<MarkedPullRequest, String>,
    /// The pull requests that lost marks in the current run; emptied when
    /// the run ends.
    failed_this_run: HashSet<MarkedPullRequest>,
}

/// One pull request's waiting marks: the latest wish per path.
#[derive(Debug)]
struct PendingMarks {
    pull_request: MarkedPullRequest,
    marks: BTreeMap<String, ViewedMark>,
}

impl ViewedMarkQueue {
    /// Adds the wish that `change.path` of `pull_request` be `change.mark`,
    /// replacing an earlier wish for that file; `node_id` when the caller
    /// already knows it.
    pub fn enqueue(
        &mut self,
        pull_request: MarkedPullRequest,
        node_id: Option<String>,
        change: ViewedFileChange,
    ) {
        if let Some(node_id) = node_id {
            self.node_ids.insert(pull_request.clone(), node_id);
        }
        self.marks_of(pull_request).insert(change.path, change.mark);
    }

    /// Whether no mark waits to be sent.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Why marks of each pull request were not sent to GitHub; a pull
    /// request is absent once a send for it succeeded in a run where none
    /// of its chunks failed.
    pub fn errors(&self) -> &HashMap<MarkedPullRequest, String> {
        &self.errors
    }

    /// Takes the next chunk to send: up to `MAX_VIEWED_CHANGES_PER_REQUEST`
    /// marks of the first waiting pull request, with its node id when known.
    /// Finding nothing left ends the run.
    pub fn take_batch(&mut self) -> Option<ViewedMarkBatch> {
        let Some(first) = self.pending.first_mut() else {
            self.failed_this_run.clear();
            return None;
        };

        // Split off the first chunk of paths; the rest wait for the next batch.
        let rest = first
            .marks
            .keys()
            .nth(MAX_VIEWED_CHANGES_PER_REQUEST)
            .cloned()
            .map(|split_at| first.marks.split_off(&split_at))
            .unwrap_or_default();
        let taken = std::mem::replace(&mut first.marks, rest);
        let pull_request = first.pull_request.clone();
        if first.marks.is_empty() {
            self.pending.remove(0);
        }

        // Hand out the chunk with the node id known so far.
        Some(ViewedMarkBatch {
            node_id: self.node_ids.get(&pull_request).cloned(),
            pull_request,
            changes: taken
                .into_iter()
                .map(|(path, mark)| ViewedFileChange { path, mark })
                .collect(),
        })
    }

    /// Applies what sending `batch` ended in, as `decide_after_send`
    /// decides, and says when the next send may start.
    pub fn finish_batch(&mut self, batch: ViewedMarkBatch, outcome: &SendOutcome) -> NextSend {
        // A node id the send looked up is kept for the rest of the session.
        if let Some(node_id) = &batch.node_id {
            self.node_ids
                .insert(batch.pull_request.clone(), node_id.clone());
        }

        // Decide once, then carry it out.
        match decide_after_send(outcome, self.throttled_attempts) {
            SendDecision::Done => {
                self.throttled_attempts = 0;
                // Only a run without a failure for this pull request clears its error.
                if !self.failed_this_run.contains(&batch.pull_request) {
                    self.errors.remove(&batch.pull_request);
                }
                NextSend::Now
            }
            SendDecision::Requeue { wait } => {
                self.throttled_attempts += 1;
                self.requeue(batch);
                NextSend::After(wait)
            }
            SendDecision::Drop { error } => {
                self.throttled_attempts = 0;
                self.record_failure(batch.pull_request, error);
                NextSend::Now
            }
            SendDecision::GiveUp { error } => {
                self.throttled_attempts = 0;
                self.give_up(batch.pull_request, &error);
                NextSend::Now
            }
        }
    }

    /// Drops every waiting mark after throttling outlasted the attempts:
    /// GitHub throttles the token, so the other pull requests would only
    /// wait the same way. Each pull request that lost marks keeps `error`;
    /// marks queued later start afresh.
    fn give_up(&mut self, throttled: MarkedPullRequest, error: &str) {
        let dropped = std::mem::take(&mut self.pending);
        for pull_request in
            std::iter::once(throttled).chain(dropped.into_iter().map(|marks| marks.pull_request))
        {
            self.record_failure(pull_request, error.to_owned());
        }
    }

    /// Keeps `error` for `pull_request`, beyond later successes of this run.
    fn record_failure(&mut self, pull_request: MarkedPullRequest, error: String) {
        self.failed_this_run.insert(pull_request.clone());
        self.errors.insert(pull_request, error);
    }

    /// Puts a throttled chunk back, except files with a newer wish queued
    /// meanwhile: those keep the newer one.
    fn requeue(&mut self, batch: ViewedMarkBatch) {
        let marks = self.marks_of(batch.pull_request);
        for change in batch.changes {
            marks.entry(change.path).or_insert(change.mark);
        }
    }

    /// The waiting marks of `pull_request`, added at the end when it has none.
    fn marks_of(&mut self, pull_request: MarkedPullRequest) -> &mut BTreeMap<String, ViewedMark> {
        let found = self
            .pending
            .iter()
            .position(|pending| pending.pull_request == pull_request);
        let index = found.unwrap_or_else(|| {
            self.pending.push(PendingMarks {
                pull_request,
                marks: BTreeMap::new(),
            });
            self.pending.len() - 1
        });
        &mut self.pending[index].marks
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use qd_github::RepoRef;

    use super::super::send_decision::MAX_THROTTLED_ATTEMPTS;
    use super::*;

    fn pull_request(number: u64) -> MarkedPullRequest {
        MarkedPullRequest {
            repo: RepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            number,
        }
    }

    fn change(path: &str, mark: ViewedMark) -> ViewedFileChange {
        ViewedFileChange {
            path: path.into(),
            mark,
        }
    }

    fn throttled() -> SendOutcome {
        SendOutcome::Throttled {
            retry_after: None,
            message: "slow down".into(),
        }
    }

    /// The latest wish per file wins, so a toggle and its Undo send one mark.
    #[test]
    fn coalesces_wishes_per_file() {
        let mut queue = ViewedMarkQueue::default();
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Viewed));
        queue.enqueue(pull_request(1), None, change("b.rs", ViewedMark::Viewed));
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Unviewed));

        let batch = queue.take_batch().unwrap();
        assert_eq!(
            batch.changes,
            [
                change("a.rs", ViewedMark::Unviewed),
                change("b.rs", ViewedMark::Viewed)
            ]
        );
        assert!(queue.is_empty());
        assert_eq!(queue.take_batch(), None);
    }

    /// Chunks hold at most the request limit, one pull request each, in arrival order.
    #[test]
    fn chunks_per_pull_request() {
        let mut queue = ViewedMarkQueue::default();
        for index in 0..=MAX_VIEWED_CHANGES_PER_REQUEST {
            queue.enqueue(
                pull_request(2),
                Some("PR_2".into()),
                change(&format!("{index:03}.rs"), ViewedMark::Viewed),
            );
        }
        queue.enqueue(pull_request(1), None, change("x.rs", ViewedMark::Viewed));

        let first = queue.take_batch().unwrap();
        assert_eq!(first.pull_request, pull_request(2));
        assert_eq!(first.node_id.as_deref(), Some("PR_2"));
        assert_eq!(first.changes.len(), MAX_VIEWED_CHANGES_PER_REQUEST);
        let second = queue.take_batch().unwrap();
        assert_eq!(second.pull_request, pull_request(2));
        assert_eq!(second.changes, [change("050.rs", ViewedMark::Viewed)]);
        let third = queue.take_batch().unwrap();
        assert_eq!(third.pull_request, pull_request(1));
        assert_eq!(third.node_id, None);
        assert!(queue.is_empty());
    }

    /// A throttled chunk comes back after GitHub's wait, without undoing
    /// wishes queued while it was in flight.
    #[test]
    fn throttled_chunk_does_not_clobber_newer_wishes() {
        let mut queue = ViewedMarkQueue::default();
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Viewed));
        queue.enqueue(pull_request(1), None, change("b.rs", ViewedMark::Viewed));
        let batch = queue.take_batch().unwrap();

        // The user unmarks a.rs while the chunk is being sent.
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Unviewed));
        let next = queue.finish_batch(batch, &throttled());
        assert_eq!(next, NextSend::After(Duration::from_secs(60)));

        let retried = queue.take_batch().unwrap();
        assert_eq!(
            retried.changes,
            [
                change("a.rs", ViewedMark::Unviewed),
                change("b.rs", ViewedMark::Viewed)
            ]
        );
        assert!(queue.errors().is_empty());
    }

    /// The throttle cap counts sends in a row across pull requests; giving
    /// up drops every waiting mark, records the error on each pull request
    /// that lost marks, and marks queued afterwards start a fresh count.
    #[test]
    fn giving_up_drops_the_whole_queue() {
        let mut queue = ViewedMarkQueue::default();
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Viewed));
        queue.enqueue(pull_request(2), None, change("b.rs", ViewedMark::Viewed));
        queue.enqueue(pull_request(3), None, change("c.rs", ViewedMark::Viewed));
        for _ in 1..MAX_THROTTLED_ATTEMPTS {
            let batch = queue.take_batch().unwrap();
            assert!(matches!(
                queue.finish_batch(batch, &throttled()),
                NextSend::After(_)
            ));
        }

        // The fifth throttle in a row ends sending: nothing is left to try.
        let batch = queue.take_batch().unwrap();
        assert_eq!(queue.finish_batch(batch, &throttled()), NextSend::Now);
        assert!(queue.is_empty());
        for number in 1..=3 {
            assert_eq!(
                queue
                    .errors()
                    .get(&pull_request(number))
                    .map(String::as_str),
                Some("slow down")
            );
        }

        // A later mark is tried again, with the full count of attempts.
        queue.enqueue(pull_request(1), None, change("d.rs", ViewedMark::Viewed));
        let batch = queue.take_batch().unwrap();
        assert!(matches!(
            queue.finish_batch(batch, &throttled()),
            NextSend::After(_)
        ));
    }

    /// A failure drops its chunk and is remembered for its pull request
    /// until a success for that same pull request in a later run; a
    /// success elsewhere leaves it. A node id the failed send looked up is
    /// kept. Each run ends as the send loop ends it: nothing left to take.
    #[test]
    fn failure_is_kept_per_pull_request() {
        let error_of =
            |queue: &ViewedMarkQueue, number| queue.errors().get(&pull_request(number)).cloned();
        let mut queue = ViewedMarkQueue::default();
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Viewed));
        let mut batch = queue.take_batch().unwrap();
        batch.node_id = Some("PR_1".into());
        queue.finish_batch(batch, &SendOutcome::Failed("no access".into()));
        assert_eq!(queue.take_batch(), None);
        assert_eq!(error_of(&queue, 1).as_deref(), Some("no access"));

        // Another pull request's success leaves the error where it is.
        queue.enqueue(pull_request(2), None, change("b.rs", ViewedMark::Viewed));
        let batch = queue.take_batch().unwrap();
        queue.finish_batch(batch, &SendOutcome::Sent);
        assert_eq!(queue.take_batch(), None);
        assert_eq!(error_of(&queue, 1).as_deref(), Some("no access"));

        // Its own success in a later run clears it.
        queue.enqueue(pull_request(1), None, change("c.rs", ViewedMark::Viewed));
        let batch = queue.take_batch().unwrap();
        assert_eq!(batch.node_id.as_deref(), Some("PR_1"));
        assert_eq!(queue.finish_batch(batch, &SendOutcome::Sent), NextSend::Now);
        assert!(queue.errors().is_empty());
    }

    /// Within one run a later chunk's success does not hide an earlier
    /// chunk's failure (a Reset of many files whose first chunk failed);
    /// the next run's success clears it.
    #[test]
    fn failure_survives_successes_of_the_same_run() {
        let mut queue = ViewedMarkQueue::default();
        for index in 0..MAX_VIEWED_CHANGES_PER_REQUEST * 2 + 20 {
            queue.enqueue(
                pull_request(1),
                Some("PR_1".into()),
                change(&format!("{index:03}.rs"), ViewedMark::Unviewed),
            );
        }

        // The first chunk fails, the other two succeed: the error stays.
        let batch = queue.take_batch().unwrap();
        queue.finish_batch(batch, &SendOutcome::Failed("no access".into()));
        for _ in 0..2 {
            let batch = queue.take_batch().unwrap();
            queue.finish_batch(batch, &SendOutcome::Sent);
        }
        assert_eq!(queue.take_batch(), None);
        assert_eq!(
            queue.errors().get(&pull_request(1)).map(String::as_str),
            Some("no access")
        );

        // A success in the next run clears it.
        queue.enqueue(pull_request(1), None, change("a.rs", ViewedMark::Viewed));
        let batch = queue.take_batch().unwrap();
        queue.finish_batch(batch, &SendOutcome::Sent);
        assert!(queue.errors().is_empty());
    }
}
