use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::RequestBuilder;
use ureq::http::StatusCode;

use crate::graphql_response::GraphQlResponse;
use crate::http_response::HttpResponse;
use crate::pull_request_revision::PullRequestRefs;
use crate::pull_request_stack::StackResponse;
use crate::search_issue::SearchIssue;
use crate::{
    ApiUsage, ConditionalResponse, DownloadProgress, ETag, GitHubError, PullRequest,
    PullRequestStack, RepoRef, RevisionCheck,
};

pub(crate) const API_BASE: &str = "https://api.github.com";
pub(crate) const API_VERSION: &str = "2022-11-28";
const USER_AGENT: &str = concat!("quarterdeck/", env!("CARGO_PKG_VERSION"));
/// The JSON answers of the REST API.
pub(crate) const JSON_MEDIA_TYPE: &str = "application/vnd.github+json";
/// A blob's content as it is, not base64 in JSON.
pub(crate) const RAW_MEDIA_TYPE: &str = "application/vnd.github.raw+json";
/// GitHub's maximum page size.
pub(crate) const PAGE_SIZE: &str = "100";

/// Blocking, authenticated GitHub REST client. Cheap to clone: clones share
/// the connection pool and the usage counts.
#[derive(Clone)]
pub struct GitHubClient {
    agent: Agent,
    token: String,
    usage: ApiUsage,
    /// The viewer's login once asked for; shared by clones, so it is asked once.
    viewer_login: Arc<OnceLock<String>>,
}

impl GitHubClient {
    /// A client that sends `token` as a bearer token.
    pub fn new(token: impl Into<String>) -> Self {
        // Non-success statuses come back as responses so their body can be reported.
        // A renamed repository redirects within the API host: the token goes along,
        // so a private one answers instead of a 404.
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
            .build()
            .into();
        Self {
            agent,
            token: token.into(),
            usage: ApiUsage::default(),
            viewer_login: Arc::default(),
        }
    }

    /// The token requests are sent with, for git to fetch commits of
    /// private repositories with.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The login known for the token, once [`Self::viewer_login`] asked.
    pub(crate) fn known_viewer_login(&self) -> &OnceLock<String> {
        &self.viewer_login
    }

    /// The requests this client (and its clones) sent and the budgets left.
    pub fn usage(&self) -> &ApiUsage {
        &self.usage
    }

    /// The HTTP agent, for requests built in sibling files.
    pub(crate) fn agent(&self) -> &Agent {
        &self.agent
    }

    /// Sends `builder` (a PUT, PATCH or POST) with a JSON body under API
    /// version `api_version`, and returns the answer's body.
    pub(crate) fn send_json(
        &self,
        builder: RequestBuilder<ureq::typestate::WithBody>,
        body: &serde_json::Value,
        api_version: &str,
    ) -> Result<String, GitHubError> {
        let builder = self.with_versioned_headers(builder, JSON_MEDIA_TYPE, None, api_version);
        Ok(self
            .read_response(builder.send_json(body)?, &mut |_| {})?
            .body)
    }

    /// Sends a GET under API version `api_version` and returns the body.
    pub(crate) fn send_versioned_get(
        &self,
        url: &str,
        api_version: &str,
    ) -> Result<String, GitHubError> {
        let builder =
            self.with_versioned_headers(self.agent.get(url), JSON_MEDIA_TYPE, None, api_version);
        Ok(self.read_response(builder.call()?, &mut |_| {})?.body)
    }

    /// Sends a DELETE.
    pub(crate) fn send_delete(&self, url: &str) -> Result<(), GitHubError> {
        let builder = self.with_headers(self.agent.delete(url), JSON_MEDIA_TYPE, None);
        self.read_response(builder.call()?, &mut |_| {})?;
        Ok(())
    }

    /// Sends a GraphQL query or mutation and decodes its data; GraphQL
    /// errors (reported with status 200) become [`GitHubError::GraphQl`]
    /// with their types, a used-up budget (`RATE_LIMITED`) a throttling error.
    pub(crate) fn graphql<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: &serde_json::Value,
    ) -> Result<T, GitHubError> {
        self.graphql_answer(query, variables, None)?.into_data()
    }

    /// [`Self::graphql`] given up after `timeout` from sending to the end of
    /// the answer, for a request the reader waits on, whose hang would
    /// otherwise hold them for good. Only this request has the limit; the
    /// agent's other requests keep theirs. A timeout is
    /// [`GitHubError::Http`], after which GitHub may or may not have acted.
    pub(crate) fn graphql_within<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: &serde_json::Value,
        timeout: Duration,
    ) -> Result<T, GitHubError> {
        self.graphql_answer(query, variables, Some(timeout))?
            .into_data()
    }

    /// [`Self::graphql`], keeping data GitHub sent without the parts the
    /// token may not read (`FORBIDDEN` errors) instead of failing.
    pub(crate) fn graphql_allowing_forbidden<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: &serde_json::Value,
    ) -> Result<T, GitHubError> {
        self.graphql_answer(query, variables, None)?
            .into_data_or_forbidden()
    }

    /// Sends a GraphQL query or mutation and decodes the whole answer,
    /// within `timeout` when given (else the agent's limits).
    fn graphql_answer<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: &serde_json::Value,
        timeout: Option<Duration>,
    ) -> Result<GraphQlResponse<T>, GitHubError> {
        let request = serde_json::json!({ "query": query, "variables": variables });
        let post = self.agent.post(format!("{API_BASE}/graphql"));
        let post = match timeout {
            Some(timeout) => post.config().timeout_global(Some(timeout)).build(),
            None => post,
        };
        let builder = self.with_headers(post, JSON_MEDIA_TYPE, None);
        let response = self.read_response(builder.send_json(&request)?, &mut |_| {})?;
        decode_graphql_answer(&response)
    }

    /// A pull request by number, open, closed or merged, shaped like the
    /// search results (same id, no branches, stack or viewer review), for a
    /// stack layer in no list or a pull request opened by number. A number
    /// that is an issue's is [`GitHubError::NotAPullRequest`]. One request.
    pub fn pull_request_by_number(
        &self,
        repo: &RepoRef,
        number: u64,
    ) -> Result<PullRequest, GitHubError> {
        let issue: SearchIssue =
            self.get_json(&format!("{}/issues/{number}", repo.api_url()), &[])?;
        if !issue.is_pull_request() {
            return Err(GitHubError::NotAPullRequest { number });
        }
        issue.into_pull_request().ok_or_else(|| GitHubError::Api {
            status: StatusCode::OK.as_u16(),
            body: format!("issue {number} has no repository URL"),
        })
    }

    /// The head and base commits of a pull request and its file count, unless
    /// unchanged since the response tagged `etag` (then it is free).
    pub fn pull_request_revision(
        &self,
        repo: &RepoRef,
        number: u64,
        etag: Option<&ETag>,
    ) -> Result<ConditionalResponse<RevisionCheck>, GitHubError> {
        let url = format!("{}/pulls/{number}", repo.api_url());
        let refs = self.get_conditional::<PullRequestRefs>(&url, etag)?;
        Ok(refs.map(PullRequestRefs::into_check))
    }

    /// A stack with all its layers, unless unchanged since the response
    /// tagged `etag` (then it is free).
    pub fn pull_request_stack(
        &self,
        repo: &RepoRef,
        number: u64,
        etag: Option<&ETag>,
    ) -> Result<ConditionalResponse<PullRequestStack>, GitHubError> {
        let url = format!("{}/stacks/{number}", repo.api_url());
        let stack = self.get_conditional::<StackResponse>(&url, etag)?;
        Ok(stack.map(|stack| stack.into_stack(repo)))
    }

    /// Sends a GET conditional on `etag` (when given) and decodes the JSON
    /// body; `304 Not Modified` is [`ConditionalResponse::NotModified`],
    /// which GitHub does not count against the rate limit.
    fn get_conditional<T: DeserializeOwned>(
        &self,
        url: &str,
        etag: Option<&ETag>,
    ) -> Result<ConditionalResponse<T>, GitHubError> {
        let response = self.get(url, &[], etag, JSON_MEDIA_TYPE, &mut |_| {})?;
        if response.status == StatusCode::NOT_MODIFIED {
            return Ok(ConditionalResponse::NotModified);
        }
        Ok(ConditionalResponse::Modified {
            value: serde_json::from_str(&response.body)?,
            etag: response.etag,
        })
    }

    /// Sends an authenticated GET and decodes the JSON body.
    pub(crate) fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, GitHubError> {
        let response = self.get(url, query, None, JSON_MEDIA_TYPE, &mut |_| {})?;
        Ok(serde_json::from_str(&response.body)?)
    }

    /// Sends an authenticated GET for `accept`, conditional on `etag` when
    /// given, and reads the answer whole.
    pub(crate) fn get(
        &self,
        url: &str,
        query: &[(&str, &str)],
        etag: Option<&ETag>,
        accept: &str,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<HttpResponse, GitHubError> {
        let mut request = self.with_headers(self.agent.get(url), accept, etag);
        for (key, value) in query {
            request = request.query(*key, *value);
        }
        self.read_response_body(request.call()?, on_progress, accept == RAW_MEDIA_TYPE)
    }

    /// Adds the headers GitHub requires for REST v3, the media type wanted
    /// and, for a conditional request, the tag of the last answer.
    pub(crate) fn with_headers<B>(
        &self,
        request: RequestBuilder<B>,
        accept: &str,
        etag: Option<&ETag>,
    ) -> RequestBuilder<B> {
        self.with_versioned_headers(request, accept, etag, API_VERSION)
    }

    /// [`Self::with_headers`] under API version `api_version`.
    fn with_versioned_headers<B>(
        &self,
        request: RequestBuilder<B>,
        accept: &str,
        etag: Option<&ETag>,
        api_version: &str,
    ) -> RequestBuilder<B> {
        let request = request
            .header("Accept", accept)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", api_version);
        match etag {
            Some(etag) => request.header("If-None-Match", etag.as_str()),
            None => request,
        }
    }
}

/// A GraphQL answer decoded; one refused with an error of type
/// `RATE_LIMITED` (status 200) is a throttling error, so every caller backs
/// off. Decided here once: [`GitHubError::RateLimited`] until the reset only
/// when the response's headers show nothing remaining; otherwise (a
/// per-minute or secondary limit with budget left, or no headers)
/// [`GitHubError::SlowDown`], for the `retry-after` seconds when sent, else
/// for an unknown wait.
fn decode_graphql_answer<T: DeserializeOwned>(
    response: &HttpResponse,
) -> Result<GraphQlResponse<T>, GitHubError> {
    let answer = GraphQlResponse::<T>::parse(&response.body)?;
    if !answer.is_rate_limited() {
        return Ok(answer);
    }
    let used_up = response.budget.filter(|(_, limit)| limit.remaining == 0);
    Err(match used_up {
        Some((resource, limit)) => GitHubError::RateLimited {
            resource: resource.name(),
            resets_at: limit.resets_at,
        },
        None => GitHubError::SlowDown {
            retry_after_seconds: response.retry_after_seconds,
        },
    })
}

/// An answer GitHub sent with status 200 that does not hold what was asked
/// (no such pull request, a repeated cursor, a revision mismatch), as an
/// API error; GraphQL's own errors are [`GitHubError::GraphQl`].
pub(crate) fn graphql_error(message: String) -> GitHubError {
    GitHubError::Api {
        status: StatusCode::OK.as_u16(),
        body: message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RateLimit, RateLimitResource};

    /// An answer as read, with status 200, `budget` from its headers and
    /// their `retry-after` seconds.
    fn answer(
        body: &str,
        budget: Option<(RateLimitResource, RateLimit)>,
        retry_after_seconds: Option<u64>,
    ) -> HttpResponse {
        HttpResponse {
            status: StatusCode::OK,
            body: body.to_owned(),
            etag: None,
            next_page: None,
            budget,
            retry_after_seconds,
        }
    }

    /// A GraphQL budget with `remaining` left, refilling at a fixed time.
    fn graphql_budget(remaining: u32) -> (RateLimitResource, RateLimit) {
        (
            RateLimitResource::GraphQl,
            RateLimit {
                limit: 5000,
                remaining,
                resets_at: 1_900_000_000,
            },
        )
    }

    /// Decodes a `RATE_LIMITED` answer, which must fail.
    fn rate_limited_error(response: &HttpResponse) -> GitHubError {
        decode_graphql_answer::<serde_json::Value>(response)
            .err()
            .unwrap()
    }

    const RATE_LIMITED_BODY: &str = r#"{"data": null, "errors": [{"type": "RATE_LIMITED", "message": "API rate limit already exceeded for user ID 1."}]}"#;

    /// A `RATE_LIMITED` answer whose headers show the budget used up waits
    /// until the reported reset.
    #[test]
    fn used_up_budget_waits_for_the_reset() {
        let error = rate_limited_error(&answer(RATE_LIMITED_BODY, Some(graphql_budget(0)), None));
        assert!(error.is_throttled());
        assert!(matches!(
            error,
            GitHubError::RateLimited {
                resource: "GraphQL",
                resets_at: 1_900_000_000
            }
        ));
    }

    /// With budget left (a per-minute or secondary limit) it is a slowdown,
    /// for GitHub's `retry-after` when sent, else for an unknown wait; no
    /// headers at all give an unknown wait too.
    #[test]
    fn limit_with_budget_left_slows_down() {
        let error = rate_limited_error(&answer(
            RATE_LIMITED_BODY,
            Some(graphql_budget(4000)),
            Some(30),
        ));
        assert!(matches!(
            error,
            GitHubError::SlowDown {
                retry_after_seconds: Some(30)
            }
        ));
        assert_eq!(
            error.retry_after(),
            Some(std::time::Duration::from_secs(30))
        );

        let error =
            rate_limited_error(&answer(RATE_LIMITED_BODY, Some(graphql_budget(4000)), None));
        assert!(matches!(
            error,
            GitHubError::SlowDown {
                retry_after_seconds: None
            }
        ));

        let error = rate_limited_error(&answer(RATE_LIMITED_BODY, None, None));
        assert!(error.is_throttled());
        assert_eq!(error.retry_after(), None);
    }

    /// An ordinary GraphQL error fails as a GraphQL error with its type,
    /// not throttling, shown as the 200 answer it is.
    #[test]
    fn ordinary_graphql_error_stays_a_graphql_error() {
        let body = r#"{"data": null, "errors": [{"type": "NOT_FOUND", "message": "Could not resolve to a PullRequest"}]}"#;
        let decoded =
            decode_graphql_answer::<serde_json::Value>(&answer(body, None, None)).unwrap();
        let error = decoded.into_data().err().unwrap();
        assert!(!error.is_throttled());
        assert_eq!(error.retry_after(), None);
        assert!(matches!(
            &error,
            GitHubError::GraphQl { problems, data: crate::GraphQlDataShape::Absent, .. }
                if problems.len() == 1 && problems[0].kind.as_deref() == Some("NOT_FOUND")
        ));
        assert_eq!(
            error.to_string(),
            "GitHub API returned 200: Could not resolve to a PullRequest"
        );
    }
}
