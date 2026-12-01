/// Whether a file load asks GitHub for the pull request's commits when the
/// cache holds files confirmed for its current `updated_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitCheck {
    /// Files confirmed for the pull request's `updated_at` are current: no
    /// request. Opening a pull request and a newer `updated_at` load this way.
    WhenUpdated,
    /// Ask anyway, conditionally (free when nothing changed): the search
    /// index a queue refresh reads `updated_at` from can lag behind a push,
    /// so the refresh re-checks the shown pull request's commits this way.
    Always,
}
