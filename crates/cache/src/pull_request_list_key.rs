/// Name of an ordered list of pull requests in the cache, such as the
/// review-requested queue. Written by the app, stored in `pr_lists.list_key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PullRequestListKey(&'static str);

impl PullRequestListKey {
    /// Open pull requests that request the viewer's review.
    pub const REVIEW_REQUESTED: Self = Self("review_requested");
    /// Others' open pull requests the viewer has reviewed.
    pub const REVIEWED: Self = Self("reviewed");
    /// The viewer's own open pull requests.
    pub const AUTHORED: Self = Self("authored");
    /// Others' open pull requests in the watched repositories.
    pub const OTHERS: Self = Self("others");
    /// Pull requests the viewer opened by number or link (any state, at
    /// most 20, newest first); being in a list keeps them from expiring.
    pub const OPENED: Self = Self("opened");
    /// The pinned pull requests whose rows are cached (any state, at most
    /// 20, in pin order); being in a list keeps them from expiring. The
    /// pins themselves are user data (`pinned_pull_requests`).
    pub const PINNED: Self = Self("pinned");

    /// The key as stored in SQLite.
    pub fn as_str(self) -> &'static str {
        self.0
    }
}
