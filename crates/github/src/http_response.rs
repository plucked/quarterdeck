use ureq::http::StatusCode;

use crate::{ETag, RateLimit, RateLimitResource};

/// One answer from GitHub, read whole.
pub(crate) struct HttpResponse {
    pub status: StatusCode,
    pub body: String,
    pub etag: Option<ETag>,
    pub next_page: Option<String>,
    /// The budget its `x-ratelimit-*` headers reported, when they did.
    pub budget: Option<(RateLimitResource, RateLimit)>,
    /// How many seconds its `retry-after` header asked to wait, when it did.
    pub retry_after_seconds: Option<u64>,
}
