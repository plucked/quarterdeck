use std::time::Instant;

use gpui::Context;
use qd_cache::PullRequestListKey;
use qd_github::{GitHubClient, PullRequest};

use super::ReviewQueue;
use super::opened_reread::OpenedReread;
use super::queue_lists::QueueLists;
use super::selection_origin::SelectionOrigin;
use crate::shared_cache::SharedCache;

impl ReviewQueue {
    /// Selects the opened pull request with id `id` from what is known at
    /// once, then re-reads it as [`Self::reread_opened`] allows.
    pub(super) fn select_opened(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(pull_request) = self.lists.find_opened(id).cloned() else {
            return;
        };
        let was_selected = self
            .selected
            .as_ref()
            .is_some_and(|selected| selected.id == id);
        self.select_pull_request(pull_request.clone(), SelectionOrigin::Opened, cx);
        // Selected before from elsewhere (a cached launch): it is the opened one now.
        self.selection_origin = SelectionOrigin::Opened;
        self.reread_opened(pull_request, was_selected, cx);
    }

    /// Once the launch refresh settled: the opened pull request selected
    /// (restored from the last session) is read again once, so its title
    /// and state are current without a click. Later refreshes find it read.
    pub(super) fn reread_selected_opened(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected.as_ref().filter(|selected| {
            self.selection_origin == SelectionOrigin::Opened
                && self.lists.find_opened(selected.id).is_some()
        });
        if let Some(pull_request) = selected.cloned() {
            self.reread_opened(pull_request, true, cx);
        }
    }

    /// Asks GitHub for the issue of the opened `pull_request` again (1 core
    /// request) to bring its title, state and `updated_at` up to date, as
    /// [`OpenedReread::decide`] allows: always when not read this session,
    /// else not when it `was_selected` already or was read within a
    /// minute. A refresh of the queue never fetches opened pull requests.
    fn reread_opened(
        &mut self,
        pull_request: PullRequest,
        was_selected: bool,
        cx: &mut Context<Self>,
    ) {
        let id = pull_request.id;
        let now = Instant::now();
        let last_read = self.opened_read_at.get(&id).copied();
        match OpenedReread::decide(was_selected, last_read, now) {
            OpenedReread::Now => {}
            OpenedReread::AlreadySelected | OpenedReread::Fresh => return,
        }
        let Ok(client) = self.services.github.clone() else {
            return;
        };
        self.opened_read_at.insert(id, now);
        let cache = self.services.cache.clone();
        self.opened_refresh_task = Some(cx.spawn(async move |queue, cx| {
            let refetched = cx
                .background_executor()
                .spawn(async move { refetch_opened(&client, &cache, &pull_request) })
                .await;
            queue
                .update(cx, |queue, cx| queue.apply_refetched_opened(refetched, cx))
                .ok();
        }));
    }

    /// Notes that the opened pull request `id` was just read from GitHub,
    /// so picking it within the minute asks nothing.
    pub(super) fn record_opened_read(&mut self, id: u64) {
        self.opened_read_at.insert(id, Instant::now());
    }

    /// Takes a re-read opened pull request in: its row, and the detail
    /// when it is the one shown. A failure keeps what was known (stderr).
    pub(super) fn apply_refetched_opened(
        &mut self,
        refetched: anyhow::Result<PullRequest>,
        cx: &mut Context<Self>,
    ) {
        let pull_request = match refetched {
            Ok(pull_request) => pull_request,
            Err(error) => {
                eprintln!("opened pull request: keeping what was known: {error:#}");
                return;
            }
        };
        // Gone from the group meanwhile, or unchanged: nothing to show.
        if self
            .lists
            .find_opened(pull_request.id)
            .is_none_or(|known| known == &pull_request)
        {
            return;
        }
        self.change_opened(
            |lists| {
                lists.update_opened(pull_request.clone());
            },
            cx,
        );
        let is_shown = self.selection_origin == SelectionOrigin::Opened
            && self.is_selected(&pull_request.repo, pull_request.number);
        if is_shown {
            self.set_selected(Some(pull_request), SelectionOrigin::Opened, None, cx);
        }
    }

    /// Takes the opened pull request with id `id` out of the Opened group
    /// (its ×); the detail keeps showing it until another selection.
    pub(super) fn remove_opened(&mut self, id: u64, cx: &mut Context<Self>) {
        self.change_opened(
            |lists| {
                lists.remove_opened(id);
            },
            cx,
        );
    }

    /// After the lists were replaced: the opened ones a tab now shows leave
    /// the group, those a list holds without a row take the list's newer
    /// version ([`QueueLists::reconciled_opened`]); saved when that changed
    /// anything. Whether it did.
    pub(super) fn reconcile_opened(&mut self, cx: &mut Context<Self>) -> bool {
        let reconciled = self.lists.reconciled_opened(self.others_tab().shown());
        if reconciled == self.lists.opened {
            return false;
        }
        self.fetched.opened.clone_from(&reconciled);
        self.lists.opened = reconciled;
        self.save_opened(cx);
        true
    }

    /// Changes the opened list with `change` (in both the fetched and the
    /// shown lists, which hold the same), saves it and shows the result.
    pub(super) fn change_opened(
        &mut self,
        change: impl Fn(&mut QueueLists),
        cx: &mut Context<Self>,
    ) {
        change(&mut self.fetched);
        change(&mut self.lists);
        self.save_opened(cx);
        self.update_shown_lists();
        self.rebuild_rows();
        cx.notify();
    }

    /// Writes the opened list to the cache (list `opened`, which also keeps
    /// its pull requests from expiring), after the write before it, so the
    /// last list written is the newest.
    pub(super) fn save_opened(&mut self, cx: &mut Context<Self>) {
        let previous = self.opened_write_task.take();
        let cache = self.services.cache.clone();
        let opened = self.fetched.opened.clone();
        self.opened_write_task = Some(cx.spawn(async move |_, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let written = cx
                .background_executor()
                .spawn(async move {
                    cache
                        .lock()
                        .replace_list(PullRequestListKey::OPENED, &opened)
                })
                .await;
            if let Err(error) = written {
                eprintln!("opened pull requests: not saved: {error:#}");
            }
        }));
    }
}

/// Re-reads the issue of the opened `known` (1 core request) for its title,
/// state, labels and `updated_at`, keeping the branches, stack and review
/// known (the issues API lacks them), and caches it.
///
/// Blocking: runs on the background executor.
fn refetch_opened(
    client: &GitHubClient,
    cache: &SharedCache,
    known: &PullRequest,
) -> anyhow::Result<PullRequest> {
    let mut pull_request = client.pull_request_by_number(&known.repo, known.number)?;
    pull_request.branches.clone_from(&known.branches);
    pull_request.stack.clone_from(&known.stack);
    pull_request.viewer_review = known.viewer_review;
    cache.lock().put_pull_request(&pull_request)?;
    Ok(pull_request)
}
