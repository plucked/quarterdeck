use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use qd_cache::{AgentPublication, ReviewScope};
use qd_github::{GitHubError, PullRequest, RepoRef};
use qd_studio::{
    AgentProgress, BriefMcpRecord, BriefRecord, BriefRun, RequestLayer, StudioRequest, ToolCall,
    WorkspaceDiff, run_brief_review, studio_prompt,
};

use super::brief_code::BriefCode;
use super::change_diff_of::change_diff_of;
use super::loaded_file::LoadedFile;
use super::pending_brief::PendingBrief;
use super::review_job_error::ReviewJobError;
use super::review_publication_gate::ReviewPublicationGate;
use super::review_target::ReviewTarget;
use crate::app_services::AppServices;
use crate::brief_view::PreparedBrief;
use crate::display_text::unix_now;
use crate::shared_cache::SharedCache;
use crate::ui_state::SharedUiStateStore;

/// One brief to write, with everything its background run needs.
pub(super) struct BriefJob {
    pub run_id: String,
    pub gate: Arc<ReviewPublicationGate>,
    pub base_sha: Option<String>,
    pub services: AppServices,
    pub pull_request: PullRequest,
    /// What the brief is about; it is stored under this target's scope.
    pub target: ReviewTarget,
    /// The head commit the loaded files are of: checked out, and recorded
    /// with the brief (the version line compares it with the shown head).
    pub head_sha: Option<String>,
    /// The `claude` executable.
    pub program: PathBuf,
    /// The request without its code access, which the checkout decides.
    pub request: StudioRequest,
    /// The loaded files (shared, cheap to clone), whose patches become the
    /// workspace's `change.diff` on the background executor.
    pub files: Vec<LoadedFile>,
    /// Where the brief is stored.
    pub store: SharedUiStateStore,
}

impl BriefJob {
    /// Writes the brief: checks out the code, runs Claude Code in it, checks
    /// its answer, stores the brief for later sessions and prepares it for
    /// drawing; the workspace is removed on return. Blocks; run it on the
    /// background executor. The error says why there is no brief.
    pub fn run(
        self,
        report: &mut dyn FnMut(AgentProgress),
    ) -> Result<PreparedBrief, ReviewJobError<PendingBrief>> {
        // The layers' descriptions, then the code, then the agent in it.
        let started = Instant::now();
        let cancel = self.gate.cancellation_flag();
        let scope = self.target.viewed_scope(&self.pull_request);
        let snapshot_id = format!("head:{:?};base:{:?}", self.head_sha, self.base_sha);
        self.reserve_publication(&scope, &snapshot_id)?;
        let mut request = self.request;
        let repo = &self.pull_request.repo;
        let read_from_github = self
            .services
            .github
            .as_ref()
            .ok()
            .map(|client| move |number| client.pull_request_by_number(repo, number));
        read_layer_descriptions(
            &self.services.cache,
            read_from_github.as_ref(),
            repo,
            &mut request.layers,
        );
        let code = BriefCode::prepare(
            &self.services,
            &self.pull_request,
            self.head_sha.as_deref(),
            &change_diff_of(&self.files),
            cancel,
            report,
        )
        .map_err(|_| "Cancelled.".to_owned())?;
        request.code = code.access();
        let prompt = studio_prompt(&request);
        write_workspace_diffs(&code, &prompt.workspace_diffs)?;
        let answer = run_brief_review(
            &self.program,
            &prompt.text,
            code.workspace(),
            BriefRun {
                run_id: &self.run_id,
                snapshot_id: &snapshot_id,
                targets: prompt.targets,
            },
            cancel,
            report,
        )
        .map_err(|error| error.to_string())?;
        let duration = started.elapsed();
        let publication = AgentPublication {
            run_id: self.run_id,
            snapshot_id,
            validation_receipt: answer.validation_receipt,
            cost_usd: answer.answer.cost_usd,
            session_id: answer.answer.session_id.clone(),
            model: answer.answer.model.clone(),
            duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
            audit: answer.audit,
        };

        // Everything about the run, kept with the brief for a report.
        let record = BriefRecord {
            mcp: Some(BriefMcpRecord {
                base_sha: self.base_sha,
                run_id: publication.run_id.clone(),
                snapshot_id: publication.snapshot_id.clone(),
                validation_receipt: publication.validation_receipt.clone(),
                audit: publication.audit.clone(),
            }),
            repository: self.pull_request.repo.full_name(),
            number: self.pull_request.number,
            url: self.pull_request.html_url.clone(),
            subject: request.subject.clone(),
            layers: request.layers.clone(),
            head_sha: self.head_sha,
            reader: request.reader,
            code: request.code,
            prompt: prompt.text,
            answer: Some(answer.artifact),
            tool_calls: ToolCall::from_transcript(&answer.answer.transcript),
            transcript: Some(answer.answer.transcript),
            rejected: Vec::new(),
            cost_usd: answer.answer.cost_usd,
            session_id: answer.answer.session_id,
            model: answer.answer.model,
            duration,
            written_at: u64::try_from(unix_now()).unwrap_or(0),
        };

        // A storage failure returns the exact completed artifact for a save-only retry.
        Box::new(PendingBrief::new(scope, answer.studio, record, publication))
            .save(&self.store, &self.gate)
    }
    /// Reserves the captured scope before spending a model run, after cancellation is checked.
    fn reserve_publication(&self, scope: &ReviewScope, snapshot_id: &str) -> Result<(), String> {
        let store = self.store.lock();
        if self.gate.cancellation_flag().load(Ordering::SeqCst) {
            return Err("Cancelled.".into());
        }
        store
            .begin_brief_run(
                scope,
                &self.run_id,
                snapshot_id,
                self.head_sha.as_deref(),
                self.base_sha.as_deref(),
            )
            .map_err(|error| format!("Could not start the brief: {error}"))
    }
}

/// Fills in the descriptions of the stack layers of `repo` that lack one:
/// from the cache, else one read per layer with `read_from_github` (a
/// pull request by number, its issue; `None` without a client), cached
/// for next time by the rule of [`SharedCache::cache_pull_request_read`]:
/// a merge or close recorded on its row while the read ran is kept. A
/// layer that cannot be read keeps none; the prompt says so. Blocks:
/// background executor.
fn read_layer_descriptions(
    cache: &SharedCache,
    read_from_github: Option<&impl Fn(u64) -> Result<PullRequest, GitHubError>>,
    repo: &RepoRef,
    layers: &mut [RequestLayer],
) {
    for layer in layers
        .iter_mut()
        .filter(|layer| layer.description.is_none())
    {
        let cached = cache.lock().pull_request_by_number(repo, layer.number);
        layer.description = match (cached, read_from_github) {
            (Ok(Some(cached)), _) => cached.body,
            (Ok(None) | Err(_), Some(read)) => match read(layer.number) {
                Ok(fetched) => {
                    // The description is the read's whichever state the cached row keeps.
                    let description = fetched.body.clone();
                    if let Err(error) = cache.cache_pull_request_read(fetched) {
                        eprintln!("brief: cannot cache layer #{}: {error:#}", layer.number);
                    }
                    description
                }
                Err(error) => {
                    eprintln!("brief: cannot read layer #{}: {error:#}", layer.number);
                    None
                }
            },
            (Ok(None) | Err(_), None) => None,
        };
    }
}

/// Writes every changed file's numbered diff into the workspace
/// (`diffs/<path>.diff`), so the agent can read and cite the diffs the
/// prompt had no room for. Without a workspace there is nowhere to write; a
/// failed write is reported on stderr (those diffs then cannot be found,
/// so they are not cited).
fn write_workspace_diffs(code: &BriefCode, diffs: &[WorkspaceDiff]) -> Result<(), String> {
    let Some(folder) = code.workspace() else {
        return Ok(());
    };
    WorkspaceDiff::write_all(folder, diffs)
        .map_err(|error| format!("Could not prepare the changed files: {error}"))
}

#[cfg(test)]
mod tests {
    use qd_cache::{GitHubCache, PullRequestListKey};
    use qd_github::{PullRequestState, User};

    use super::*;

    /// Layer #5 of `octo/widgets` as GitHub answers it at `updated_at`.
    fn layer(state: PullRequestState, updated_at: &str) -> PullRequest {
        PullRequest {
            id: 5,
            number: 5,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: "Layer five".into(),
            body: Some(format!("Layer five at {updated_at}")),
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

    /// A brief's request for layer #5's description, which it lacks.
    fn layers_lacking_descriptions() -> Vec<RequestLayer> {
        vec![RequestLayer {
            number: 5,
            title: "Layer five".into(),
            description: None,
        }]
    }

    /// Reads layer #5 not cached yet; while the read runs, a refresh lists
    /// it and it is finished here (`finished` at `t5`); GitHub answers with
    /// `answer`. Returns the description taken and the cached row's state
    /// with its `updated_at`.
    fn read_while_finished_here(
        finished: PullRequestState,
        answer: &PullRequest,
    ) -> (Option<String>, PullRequestState, String) {
        let directory = tempfile::tempdir().unwrap();
        let cache = SharedCache::new(GitHubCache::open(&directory.path().join("cache")).unwrap());
        let read_from_github = |number: u64| {
            assert_eq!(number, 5);
            let mut locked = cache.lock();
            locked
                .replace_list(
                    PullRequestListKey::AUTHORED,
                    &[layer(PullRequestState::Open, "t1")],
                )
                .unwrap();
            locked.set_finished_state(5, finished, "t5").unwrap();
            Ok(answer.clone())
        };
        let mut layers = layers_lacking_descriptions();
        read_layer_descriptions(&cache, Some(&read_from_github), &answer.repo, &mut layers);
        let row = cache.lock().pull_request(5).unwrap().unwrap();
        (layers[0].description.clone(), row.state, row.updated_at)
    }

    /// A layer's read asked before a merge here and answering after it
    /// gives its description but leaves the cached row merged.
    #[test]
    fn a_layer_read_landing_after_a_merge_here_keeps_it_merged() {
        let read = read_while_finished_here(
            PullRequestState::Merged,
            &layer(PullRequestState::Open, "t4"),
        );
        assert_eq!(
            read,
            (
                Some("Layer five at t4".into()),
                PullRequestState::Merged,
                "t5".into()
            )
        );
    }

    /// A layer closed here and reopened on GitHub after that (a newer open
    /// answer) is cached open; one answering older keeps the close.
    #[test]
    fn a_layer_read_keeps_a_close_here_until_a_newer_reopen() {
        let (_, lagging, _) = read_while_finished_here(
            PullRequestState::Closed,
            &layer(PullRequestState::Open, "t4"),
        );
        assert_eq!(lagging, PullRequestState::Closed);
        let reopened = read_while_finished_here(
            PullRequestState::Closed,
            &layer(PullRequestState::Open, "t6"),
        );
        assert_eq!(
            reopened,
            (
                Some("Layer five at t6".into()),
                PullRequestState::Open,
                "t6".into()
            )
        );
    }
}
