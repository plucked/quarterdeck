/// One error of a GraphQL answer, as far as callers judge it: its kind and
/// where in the answer it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphQlProblem {
    /// GitHub's `type` for it (`FORBIDDEN`, `NOT_FOUND`, …); `None` when it
    /// gave none.
    pub kind: Option<String>,
    /// How many segments its `path` has: 0 without a path (the request as
    /// a whole), 1 at a top-level field (a mutation itself), more inside
    /// that field's result.
    pub depth: usize,
}
