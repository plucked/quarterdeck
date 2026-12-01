/// What to keep when a list (the search index, the Others sync) brings a
/// copy of a pull request whose state is known already, as
/// [`crate::ReportedState::after_listing`] decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListingDecision {
    /// The list's copy is news: take its state and `updated_at`.
    TakeListed,
    /// The list lags behind what is known (a merge, or a close it does not
    /// show yet): keep the known state and its `updated_at` with it, so a
    /// later lagging copy is still not newer; the copy's other fields are
    /// taken.
    KeepKnown,
}
