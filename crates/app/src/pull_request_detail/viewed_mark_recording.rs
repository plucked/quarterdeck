use gpui::{App, Context};
use qd_cache::ReviewScope;
use qd_github::PullRequestDiffStats;

use super::detail_event::DetailEvent;
use super::loaded_file::LoadedFile;
use super::pull_request_detail::PullRequestDetail;
use super::viewed_mark_destination::ViewedMarkDestination;
use super::viewed_toggle::ViewedToggle;
use crate::app_settings::AppSettings;
use crate::viewed_mark_sync::{ViewedMarkRequest, ViewedMarkSync};

impl PullRequestDetail {
    /// Where marks of `scope` go now, by [`ViewedMarkDestination::decide`]
    /// on the setting, the client and the shown target: the one place both
    /// sending a mark and showing a send failure ask.
    pub(super) fn viewed_mark_destination(
        &self,
        scope: &ReviewScope,
        cx: &App,
    ) -> ViewedMarkDestination<'_> {
        ViewedMarkDestination::decide(
            AppSettings::mark_viewed_on_github(cx),
            self.services.github.as_ref(),
            scope,
            &self.target,
            self.pull_request.as_ref(),
        )
    }

    /// Saves what one action's viewed toggles did to the marks of `scope`,
    /// exactly as before, and also queues the same marks for GitHub, all in
    /// one request, when [`ViewedMarkDestination::decide`] says so. Neither
    /// waits: the local write and the GitHub send are both batched in the
    /// background.
    pub(super) fn record_viewed_toggles(
        &self,
        toggles: Vec<ViewedToggle>,
        scope: &ReviewScope,
        cx: &mut Context<Self>,
    ) {
        // Decide where the mark goes, then carry it out.
        match self.viewed_mark_destination(scope, cx) {
            ViewedMarkDestination::AlsoGitHub {
                client,
                pull_request,
            } => {
                // Hand over the node id when the review state has it: saves a lookup.
                let request = ViewedMarkRequest {
                    client: client.clone(),
                    pull_request,
                    node_id: self
                        .review
                        .comments
                        .github
                        .as_ref()
                        .map(|state| state.pull_request_node_id.clone()),
                    changes: toggles.iter().map(ViewedToggle::github_change).collect(),
                };
                ViewedMarkSync::enqueue(cx, request);
            }
            ViewedMarkDestination::SettingOff
            | ViewedMarkDestination::Offline
            | ViewedMarkDestination::CombinedReview
            | ViewedMarkDestination::NotShown => {}
        }

        // The local marks are saved in every case.
        for toggle in toggles {
            toggle.record(scope.clone(), cx);
        }
        self.emit_viewed_progress(scope, self.loaded_files(), cx);
    }

    /// Reports the current viewed file count and loaded diff summary for a
    /// single-PR scope so the sidebar progress bar updates live.
    pub(super) fn emit_viewed_progress(
        &self,
        scope: &ReviewScope,
        files: &[LoadedFile],
        cx: &mut Context<Self>,
    ) {
        let ReviewScope::PullRequest(pull_request_id) = *scope else {
            return;
        };
        let diff_stats = PullRequestDiffStats {
            additions: files.iter().map(|loaded| loaded.file.additions).sum(),
            deletions: files.iter().map(|loaded| loaded.file.deletions).sum(),
            changed_files: u64::try_from(files.len()).unwrap_or(u64::MAX),
        };
        cx.emit(DetailEvent::ViewedProgressChanged {
            pull_request_id,
            viewed_count: self.file_review.viewed_count(),
            diff_stats,
        });
    }
}
