/// Whether a single comment or reply is being posted, seen from the open editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinglePostActivity {
    /// Nothing is being posted.
    Idle,
    /// The open editor's text is being posted.
    ThisEditor,
    /// Text of an editor closed since (cancelled, or of a review no longer
    /// shown) is still being posted.
    AnotherEditor,
}
