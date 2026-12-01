use std::time::Duration;

use gpui::{App, AsyncApp, BorrowAppContext, Global, Task};
use qd_github::GitHubClient;

use super::marked_pull_request::MarkedPullRequest;
use super::next_send::NextSend;
use super::viewed_mark_batch::ViewedMarkBatch;
use super::viewed_mark_queue::ViewedMarkQueue;
use super::viewed_mark_request::ViewedMarkRequest;

/// How long after the last mark the queue is sent: a burst of toggles (a
/// folder checkbox, `v` pressed repeatedly, Undo) goes out together.
const SEND_DELAY: Duration = Duration::from_secs(1);

/// Where the send task stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SendPhase {
    /// No task: nothing waits.
    Idle,
    /// Waiting for the burst to end; a new mark restarts the wait.
    Waiting,
    /// Sending, or waiting out GitHub's throttling: new marks join the
    /// running task without restarting it, so a request in flight is never
    /// cancelled and a throttling wait is never cut short.
    Sending,
}

/// The gpui global that sends viewed marks to GitHub, one way. Owned at app
/// level, so switching pull requests or closing the review does not drop
/// marks still waiting; they are not kept across a quit.
pub struct ViewedMarkSync {
    queue: ViewedMarkQueue,
    /// The client of the latest request; the app restarts on a new token.
    client: Option<GitHubClient>,
    phase: SendPhase,
    /// The task waiting for the burst to end or sending; replacing it while
    /// it waits cancels the wait.
    send_task: Option<Task<()>>,
}

impl Global for ViewedMarkSync {}

impl ViewedMarkSync {
    /// Installs the app's queue, empty.
    pub fn install(cx: &mut App) {
        cx.set_global(Self {
            queue: ViewedMarkQueue::default(),
            client: None,
            phase: SendPhase::Idle,
            send_task: None,
        });
    }

    /// Queues every mark of `request` (each replacing an earlier wish for
    /// the same file) and sends the queue a second after the last action:
    /// one scheduling per action, however many files it marked. Without the
    /// queue installed, or with no marks, nothing is queued.
    pub fn enqueue(cx: &mut App, request: ViewedMarkRequest) {
        if !cx.has_global::<Self>() || request.changes.is_empty() {
            return;
        }
        cx.update_global::<Self, _>(|sync, cx| {
            for change in request.changes {
                sync.queue.enqueue(
                    request.pull_request.clone(),
                    request.node_id.clone(),
                    change,
                );
            }
            sync.client = Some(request.client);

            // Restart the wait unless a send runs; that one picks the mark up.
            match sync.phase {
                SendPhase::Idle | SendPhase::Waiting => {
                    sync.phase = SendPhase::Waiting;
                    sync.send_task = Some(cx.spawn(async move |cx| {
                        cx.background_executor().timer(SEND_DELAY).await;
                        send_until_nothing_pending(cx).await;
                    }));
                }
                SendPhase::Sending => {}
            }
        });
    }

    /// Why viewed marks of `pull_request` were not sent to GitHub; none
    /// after a success for it, or when the queue is not installed.
    pub fn error_for<'a>(cx: &'a App, pull_request: &MarkedPullRequest) -> Option<&'a str> {
        cx.try_global::<Self>()?
            .queue
            .errors()
            .get(pull_request)
            .map(String::as_str)
    }

    /// Takes the next chunk with the client to send it, or ends the send
    /// task when nothing is left. Both happen in one main-thread step, so a
    /// mark queued right after finds either a running task or none.
    fn take_batch_or_finish(&mut self) -> Option<(ViewedMarkBatch, GitHubClient)> {
        let next = self
            .client
            .clone()
            .and_then(|client| Some((self.queue.take_batch()?, client)));
        if next.is_some() {
            self.phase = SendPhase::Sending;
        } else {
            self.phase = SendPhase::Idle;
            self.send_task = None;
        }
        next
    }
}

/// Sends chunks on the background executor until none are left, waiting out
/// GitHub's throttling between them, then ends the send task.
async fn send_until_nothing_pending(cx: &mut AsyncApp) {
    loop {
        // Take the next chunk on the main thread; stop when there is none or the app is gone.
        let next = cx.update_global::<ViewedMarkSync, _>(|sync, _| sync.take_batch_or_finish());
        let Ok(Some((batch, client))) = next else {
            return;
        };

        // Send off the main thread: one or two blocking GitHub requests.
        let (batch, outcome) = cx
            .background_executor()
            .spawn(async move { batch.send(&client) })
            .await;

        // Apply the outcome; report new errors and redraw when any pull request's error changed.
        let next_send = cx.update_global::<ViewedMarkSync, _>(|sync, cx| {
            let errors_before = sync.queue.errors().clone();
            let next_send = sync.queue.finish_batch(batch, &outcome);
            let errors = sync.queue.errors();
            for (pull_request, error) in errors {
                if errors_before.get(pull_request) != Some(error) {
                    eprintln!(
                        "cannot send viewed marks of {}#{} to GitHub: {error}",
                        pull_request.repo.full_name(),
                        pull_request.number
                    );
                }
            }
            if *errors != errors_before {
                cx.refresh_windows();
            }
            next_send
        });
        match next_send {
            Ok(NextSend::Now) => {}
            Ok(NextSend::After(wait)) => cx.background_executor().timer(wait).await,
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{RepoRef, ViewedFileChange, ViewedMark};

    use super::*;

    fn request(changes: Vec<ViewedFileChange>) -> ViewedMarkRequest {
        ViewedMarkRequest {
            client: GitHubClient::new("unused"),
            pull_request: MarkedPullRequest {
                repo: RepoRef {
                    owner: "acme".into(),
                    name: "app".into(),
                },
                number: 1,
            },
            node_id: None,
            changes,
        }
    }

    fn viewed(path: &str) -> ViewedFileChange {
        ViewedFileChange {
            path: path.into(),
            mark: ViewedMark::Viewed,
        }
    }

    /// Without the queue installed a mark has nowhere to go: nothing
    /// happens, and nothing panics.
    #[gpui::test]
    fn enqueue_without_the_queue_does_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            ViewedMarkSync::enqueue(app, request(vec![viewed("a.rs")]));
            assert!(!app.has_global::<ViewedMarkSync>());
        });
    }

    /// One action's marks are queued together with one wait scheduled; an
    /// action without marks schedules nothing. The wait is never run out,
    /// so no request is sent.
    #[gpui::test]
    fn enqueue_queues_an_action_at_once(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            ViewedMarkSync::install(app);
            ViewedMarkSync::enqueue(app, request(Vec::new()));
            assert_eq!(app.global::<ViewedMarkSync>().phase, SendPhase::Idle);

            ViewedMarkSync::enqueue(app, request(vec![viewed("a.rs"), viewed("b.rs")]));
            let sync = app.global::<ViewedMarkSync>();
            assert_eq!(sync.phase, SendPhase::Waiting);
            assert!(sync.send_task.is_some());
        });
        let batch = cx.update(|app| {
            app.update_global::<ViewedMarkSync, _>(|sync, _| sync.queue.take_batch())
        });
        assert_eq!(batch.unwrap().changes, [viewed("a.rs"), viewed("b.rs")]);
    }
}
