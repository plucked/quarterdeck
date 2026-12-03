use gpui::Context;
use qd_github::{GitHubClient, PullRequest};

use super::ReviewQueue;
use super::opening_layer::OpeningLayer;
use super::selection_origin::SelectionOrigin;
use super::stack_key::StackKey;
use crate::listed_copy::listed_copy;
use crate::pull_request_detail::LayerRequest;
use crate::shared_cache::SharedCache;

impl ReviewQueue {
    /// Shows the stack layer the detail asked for: from a list when listed,
    /// otherwise fetched from GitHub (one request) and cached.
    pub(super) fn open_layer(&mut self, request: &LayerRequest, cx: &mut Context<Self>) {
        self.startup_selection_pending = false;
        if let Some(listed) = self
            .lists
            .find_by_number(&request.repo, request.number)
            .cloned()
        {
            self.select_pull_request(listed, SelectionOrigin::Listed, cx);
            return;
        }
        let Ok(client) = self.services.github.clone() else {
            self.layer_error = Some("Opening a layer that is in no list needs GitHub.".into());
            cx.notify();
            return;
        };
        let cache = self.services.cache.clone();
        let request = request.clone();
        self.start_layer_opening(
            request.number,
            move || fetch_layer(&client, &cache, &request),
            cx,
        );
    }

    /// Starts opening layer `number`: `fetch` runs on the background
    /// executor (`fetch_layer`: its GitHub request, then the cache), and its
    /// answer lands in [`Self::finish_layer_opening`]. Replaces an opening
    /// still running; any selection drops it.
    pub(super) fn start_layer_opening(
        &mut self,
        number: u64,
        fetch: impl FnOnce() -> anyhow::Result<PullRequest> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.layer_error = None;
        let task = cx.spawn(async move |queue, cx| {
            let fetched = cx.background_executor().spawn(async move { fetch() }).await;
            queue
                .update(cx, |queue, cx| {
                    queue.finish_layer_opening(fetched, cx);
                })
                .ok();
        });
        self.opening_layer = Some(OpeningLayer::new(number, task));
        cx.notify();
    }

    /// Shows the stack layer the running layer opening fetched (nothing
    /// when none runs), selected as a stack layer, or why it could not be
    /// opened. The answer may have been asked before a merge or close done
    /// here, so it never brings the old state back, nor, unless newer, a
    /// close ([`listed_copy`]): one done this session (also while the fetch
    /// ran, after it cached its answer), and a copy the queue knows (a pin,
    /// the Opened group).
    pub(super) fn finish_layer_opening(
        &mut self,
        fetched: anyhow::Result<PullRequest>,
        cx: &mut Context<Self>,
    ) {
        let Some(opening) = self.opening_layer.take() else {
            return;
        };
        match fetched {
            Ok(fetched) => {
                // A finish here outlives an answer asked before it.
                let fetched = self.services.cache.after_finishes_here(fetched);
                let pull_request = match self.known_pull_request(fetched.id) {
                    Some(known) => listed_copy(known, &fetched),
                    None => fetched,
                };
                self.select_pull_request(pull_request, SelectionOrigin::StackLayer, cx);
            }
            Err(error) => {
                let number = opening.number;
                self.layer_error = Some(format!("Cannot open #{number}: {error:#}").into());
            }
        }
        cx.notify();
    }

    /// Opens by repository and PR number, including context rows from another tab.
    pub(super) fn open_tree_layer(
        &mut self,
        repo: &qd_github::RepoRef,
        number: u64,
        cx: &mut Context<Self>,
    ) {
        if let Some(listed) = self.lists.find_by_number(repo, number).cloned() {
            self.select_pull_request(listed, SelectionOrigin::Listed, cx);
        } else if let Some((key, index)) = self
            .trees
            .entry(repo, number)
            .and_then(|node| node.native.clone())
        {
            self.open_other_layer(&key, index, cx);
        }
    }

    /// Shows a layer of stack `key` that the shown list lacks (a click on its row).
    pub(super) fn open_other_layer(
        &mut self,
        key: &StackKey,
        layer: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self
            .stacks
            .get(key)
            .and_then(|stack| LayerRequest::of_layer(stack, layer))
        else {
            return;
        };
        self.open_layer(&request, cx);
    }
}

/// Fetches a stack layer that is in no list, with the membership the stack
/// gave it, and caches it so a relaunch can show it again, by the rule of
/// [`SharedCache::cache_pull_request_read`] (a merge or close recorded on
/// its cached row while the fetch ran is kept). Returns the copy cached.
///
/// Blocking: runs on the background executor.
fn fetch_layer(
    client: &GitHubClient,
    cache: &SharedCache,
    request: &LayerRequest,
) -> anyhow::Result<PullRequest> {
    let mut pull_request = client.pull_request_by_number(&request.repo, request.number)?;
    pull_request.stack = Some(request.membership.clone());
    cache.cache_pull_request_read(pull_request)
}
