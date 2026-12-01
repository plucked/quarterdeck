//! One-way sending of viewed marks to GitHub, queued at app level.
//!
//! Files:
//! - `viewed_mark_sync.rs`: `ViewedMarkSync`, the gpui global that queues marks, waits for a quiet second and sends them on the background executor.
//! - `viewed_mark_request.rs`: `ViewedMarkRequest`, a mark as the detail view hands it over.
//! - `viewed_mark_queue.rs`: `ViewedMarkQueue`, the marks waiting per pull request (latest wish per file wins), the batches taken from it and what a finished send changes.
//! - `next_send.rs`: `NextSend`, when the next send may start: now or after GitHub's wait.
//! - `viewed_mark_batch.rs`: `ViewedMarkBatch`, one pull request's chunk of marks for one request, and sending it.
//! - `marked_pull_request.rs`: `MarkedPullRequest`, the repository and number marks are sent to.
//! - `send_outcome.rs`: `SendOutcome`, how a send ended: sent, throttled or failed.
//! - `send_decision.rs`: `SendDecision` and `decide_after_send`, what an outcome means for the chunk: done, retry later, give up or drop.

mod marked_pull_request;
mod next_send;
mod send_decision;
mod send_outcome;
mod viewed_mark_batch;
mod viewed_mark_queue;
mod viewed_mark_request;
mod viewed_mark_sync;

pub use marked_pull_request::MarkedPullRequest;
pub use send_decision::DEFAULT_THROTTLE_WAIT;
pub use viewed_mark_request::ViewedMarkRequest;
pub use viewed_mark_sync::ViewedMarkSync;
