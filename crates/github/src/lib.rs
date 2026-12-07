//! Minimal, blocking GitHub REST client.
//!
//! Blocking on purpose: the app runs it on gpui's background executor, which
//! keeps a tokio runtime out of the process.
//!
//! Files:
//! - `blob_permalink.rs`: `BlobPermalink`, a link to lines of a file at a commit on GitHub's website, written and read back in one place.
//! - `github_client.rs`: `GitHubClient`, the authenticated REST client: headers, GET, JSON and GraphQL requests.
//! - `http_response.rs`: `HttpResponse`, one answer from GitHub read whole.
//! - `response_reading.rs`: `GitHubClient::read_response`: counts the request, keeps the budget, reads the body and turns refusals into errors.
//! - `search_requests.rs`: the queue's searches (authored, review requested, reviewed) and `GitHubClient::listed_details`.
//! - `changed_file_requests.rs`: `GitHubClient::pull_request_files` (paged) and `compare_files` (one `git diff`).
//! - `github_error.rs`: `GitHubError`, every way a call can fail.
//! - `resolve_token.rs`: finds the token: the environment, the Keychain, then the `gh` CLI.
//! - `resolved_token.rs`: `ResolvedToken`, a token and where it was found.
//! - `token_source.rs`: `TokenSource`, the environment, the Keychain or the `gh` CLI.
//! - `keychain_token.rs`: the token saved in the login Keychain: read, save, remove.
//! - `viewer_request.rs`: `GitHubClient::viewer`, the account the token belongs to.
//! - `repo_ref.rs`: `RepoRef`, an owner/name pair.
//! - `user.rs`: `User`, a GitHub account as embedded in other objects.
//! - `label.rs`: `Label`, a pull request's label.
//! - `download_avatar.rs`: `download_avatar`, a user's avatar image from GitHub's avatar host.
//! - `other_pull_requests.rs`: `GitHubClient::other_pull_requests`, others' open pull requests in chosen repositories.
//! - `other_pull_requests_update.rs`: `OtherPullRequestsUpdate`, what one repository's sync found and where the next starts.
//! - `repository_request.rs`: `GitHubClient::repository`, checks a repository exists.
//! - `pull_request.rs`: `PullRequest`, the normalized pull request.
//! - `pull_request_state.rs`: `PullRequestState`, open, closed or merged.
//! - `reported_state.rs`: `ReportedState`, a state as one source reported it, and what a list may change of a known one.
//! - `listing_decision.rs`: `ListingDecision`, take a list's copy or keep the known state and `updated_at`.
//! - `pull_request_reference.rs`: `PullRequestReference`, a pull request as a person types or pastes it: a number, `owner/name#number` or a link.
//! - `pull_request_file.rs`: `PullRequestFile`, one changed file with its patch.
//! - `search_issue.rs`: the issue shape the search API returns for a pull request.
//! - `search_response.rs`: the envelope around search results.
//! - `pull_request_revision.rs`: `PullRequestRevision`, the head and base commits of a pull request.
//! - `etag.rs`: `ETag`, the tag a conditional request sends back.
//! - `conditional_response.rs`: `ConditionalResponse`, not modified or a new value.
//! - `next_page_url.rs`: reads the next page from a `Link` header.
//! - `paged_requests.rs`: reading a list page by page, by `Link` header (`linked_pages`) or by page number and total (`numbered_pages`, `NumberedPage`).
//! - `rate_limit.rs`: `RateLimit` and `RateLimitResource`, a budget GitHub reported.
//! - `api_usage.rs`: `ApiUsage`, requests sent and budgets left, shared by clones.
//! - `revision_check.rs`: `RevisionCheck`, a pull request's commits, file count, and line counts.
//! - `download_progress.rs`: `DownloadProgress`, the bytes of a body received so far.
//! - `stack_membership.rs`: `StackMembership`, where a pull request sits in its stack.
//! - `pull_request_branches.rs`: `PullRequestBranches`, the branches a pull request comes from and goes into.
//! - `aliased_pull_requests_query.rs`: `AliasedPullRequestsQuery`, a GraphQL query reading chosen pull requests of one repository under one alias each, and its data.
//! - `pull_request_lookup_query.rs`: the GraphQL query for the branches and viewer review of chosen pull requests of one repository.
//! - `viewer_review.rs`: `ViewerReview`, the viewer's latest submitted review verdict.
//! - `pull_request_stack.rs`: `PullRequestStack`, a stack with its layers, and its response shape.
//! - `stack_layer.rs`: `StackLayer`, one pull request of a stack.
//! - `unified_diff.rs`: splits a `git diff` into changed files.
//! - `graphql_response.rs`: the envelope of a GraphQL answer, data or errors.
//! - `graphql_problem.rs`: `GraphQlProblem`, one error of a failed GraphQL answer: its type and path depth.
//! - `graphql_data_shape.rs`: `GraphQlDataShape`, what a failed GraphQL answer held as data.
//! - `line_side.rs`: `LineSide`, the old or new side of a diff line.
//! - `review_event.rs`: `ReviewEvent`, comment, approve or request changes.
//! - `review_thread.rs`: `ReviewThread` and `ThreadComment`, a conversation on the diff.
//! - `thread_subject_type.rs`: `ThreadSubjectType`, whether a conversation is on lines or on the whole file.
//! - `pull_request_review_state.rs`: `PullRequestReviewState`, what a review starts from.
//! - `review_submission.rs`: `ReviewSubmission`, a review to submit, and its parts.
//! - `review_queries.rs`: the GraphQL texts of reviewing and their answers.
//! - `review_requests.rs`: `GitHubClient`'s review calls: state, submit, edit, delete, resolve.
//! - `review_submitting.rs`: the mutations of a review submission in order and the answers each must hold, through `ReviewMutations` (the client, or recorded answers in tests).
//! - `merge_method.rs`: `MergeMethod`, merge commit, squash or rebase.
//! - `merge_options.rs`: `MergeOptions`, what merging or closing can do now, with its parts (its state is a `PullRequestState`).
//! - `merge_outcome.rs`: `MergeOutcome`, how an asynchronous merge ended or that it runs.
//! - `merge_queries.rs`: the merge options query and the asynchronous merge answers.
//! - `pull_request_requests.rs`: `GitHubClient`'s merge, close and branch deletion calls.
//! - `file_text.rs`: `FileText`, a file's whole content with its blob SHA.
//! - `file_text_location.rs`: `FileTextLocation`, a blob SHA or a path in a commit.
//! - `file_text_query.rs`: the GraphQL query of a file at a path, and its answer.
//! - `file_text_requests.rs`: `GitHubClient::file_text`, by blob (REST) or path (GraphQL).
//! - `check_contexts.rs`: check contexts accumulated across GraphQL pages.
//! - `check_outcome.rs`: `CheckOutcome`, where one check stands (failed, running, passed, …).
//! - `expected_checks.rs`: marks the checks the base branch requires and adds those not reported yet as expected.
//! - `status_check.rs`: `StatusCheck` and `CheckSource`, one check on a head commit and what produced it.
//! - `pull_request_checks.rs`: `PullRequestChecks` and `CheckDetails`, a head commit's checks or why they are hidden.
//! - `status_checks_query.rs`: the GraphQL query of a head commit's checks, page by page, and its answer.
//! - `status_check_requests.rs`: `GitHubClient::pull_request_checks`, every page of a pull request's checks.
//! - `merge_conflict.rs`: `MergeConflict` and `ConflictLocation`, a pull request (or a layer below it) that conflicts with its base.
//! - `layer_conflicts_query.rs`: the GraphQL query of whether chosen stack layers conflict with their bases.
//! - `workflow_jobs_response.rs`: the REST answers of a commit's Actions runs, their jobs and its statuses.
//! - `viewed_mark.rs`: `ViewedMark`, a file's viewed checkbox on GitHub: viewed or not.
//! - `viewed_file_change.rs`: `ViewedFileChange`, one file's viewed mark to set.
//! - `viewed_file_queries.rs`: the aliased mutation text setting viewed marks, the node id query, and their answers.
//! - `viewed_file_requests.rs`: `GitHubClient::set_files_viewed` and `pull_request_node_id`.
//! - `workflow_job_requests.rs`: `GitHubClient::workflow_job_checks`, a commit's checks read through GitHub Actions.

mod aliased_pull_requests_query;
mod api_usage;
mod blob_permalink;
mod changed_file_requests;
mod check_contexts;
mod check_outcome;
mod conditional_response;
mod download_avatar;
mod download_progress;
mod etag;
mod expected_checks;
mod file_text;
mod file_text_location;
mod file_text_query;
mod file_text_requests;
mod github_client;
mod github_error;
mod graphql_data_shape;
mod graphql_problem;
mod graphql_response;
mod http_response;
mod keychain_token;
mod label;
mod layer_conflicts_query;
mod line_side;
mod listing_decision;
mod merge_conflict;
mod merge_method;
mod merge_options;
mod merge_outcome;
mod merge_queries;
mod next_page_url;
mod other_pull_requests;
mod other_pull_requests_update;
mod paged_requests;
mod pull_request;
mod pull_request_branches;
mod pull_request_checks;
mod pull_request_diff_stats;
mod pull_request_diff_stats_query;
mod pull_request_file;
mod pull_request_lookup_query;
mod pull_request_reference;
mod pull_request_requests;
mod pull_request_review_state;
mod pull_request_revision;
mod pull_request_stack;
mod pull_request_state;
mod rate_limit;
mod repo_ref;
mod reported_state;
mod repository_request;
mod resolve_token;
mod resolved_token;
mod response_reading;
mod review_event;
mod review_queries;
mod review_requests;
mod review_submission;
mod review_submitting;
mod review_thread;
mod revision_check;
mod search_issue;
mod search_requests;
mod search_response;
mod stack_layer;
mod stack_membership;
mod status_check;
mod status_check_requests;
mod status_checks_query;
mod thread_subject_type;
mod token_source;
mod unified_diff;
mod user;
mod viewed_file_change;
mod viewed_file_queries;
mod viewed_file_requests;
mod viewed_mark;
mod viewer_request;
mod viewer_review;
mod workflow_job_requests;
mod workflow_jobs_response;

pub use api_usage::{ApiUsage, ApiUsageSnapshot};
pub use blob_permalink::BlobPermalink;
pub use changed_file_requests::MAX_LISTED_FILES;
pub use check_outcome::CheckOutcome;
pub use conditional_response::ConditionalResponse;
pub use download_avatar::download_avatar;
pub use download_progress::DownloadProgress;
pub use etag::ETag;
pub use file_text::FileText;
pub use file_text_location::FileTextLocation;
pub use github_client::GitHubClient;
pub use github_error::GitHubError;
pub use graphql_data_shape::GraphQlDataShape;
pub use graphql_problem::GraphQlProblem;
pub use keychain_token::{delete_stored_token, store_token};
pub use label::Label;
pub use line_side::LineSide;
pub use listing_decision::ListingDecision;
pub use merge_conflict::{ConflictLocation, MergeConflict};
pub use merge_method::MergeMethod;
pub use merge_options::{MergeOptions, MergePermissions, MergeQueueState, MergeReadiness};
pub use merge_outcome::MergeOutcome;
pub use other_pull_requests::SyncProgress;
pub use other_pull_requests_update::OtherPullRequestsUpdate;
pub use pull_request::PullRequest;
pub use pull_request_branches::PullRequestBranches;
pub use pull_request_checks::{CheckDetails, PullRequestChecks};
pub use pull_request_diff_stats::PullRequestDiffStats;
pub use pull_request_file::PullRequestFile;
pub use pull_request_reference::PullRequestReference;
pub use pull_request_review_state::PullRequestReviewState;
pub use pull_request_revision::PullRequestRevision;
pub use pull_request_stack::PullRequestStack;
pub use pull_request_state::PullRequestState;
pub use rate_limit::{RateLimit, RateLimitResource};
pub use repo_ref::RepoRef;
pub use reported_state::ReportedState;
pub use resolve_token::resolve_token;
pub use resolved_token::ResolvedToken;
pub use review_event::ReviewEvent;
pub use review_submission::{
    NewReviewThread, NewThreadReply, NewThreadSubject, ReviewSubmission, SubmittedPart, ThreadLines,
};
pub use review_thread::{ReviewThread, ThreadComment, ThreadPermissions};
pub use revision_check::RevisionCheck;
pub use stack_layer::StackLayer;
pub use stack_membership::StackMembership;
pub use status_check::{CheckSource, StatusCheck};
pub use thread_subject_type::ThreadSubjectType;
pub use token_source::TokenSource;
pub use user::User;
pub use viewed_file_change::ViewedFileChange;
pub use viewed_file_queries::MAX_VIEWED_CHANGES_PER_REQUEST;
pub use viewed_mark::ViewedMark;
pub use viewer_review::ViewerReview;
