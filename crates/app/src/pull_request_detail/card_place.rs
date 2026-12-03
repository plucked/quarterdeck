/// Where a comment card's row sits in its file's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardPlace {
    /// Under the line it is about.
    OnLine,
    /// Under the file header: its line is not shown (outdated, on the whole
    /// file, or outside the lines the diff shows).
    UnderHeader,
}
