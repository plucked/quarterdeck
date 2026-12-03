/// What a single newline inside a paragraph becomes when Markdown is rendered.
///
/// `CommonMark` joins such lines with a space, and so does GitHub for Markdown files. GitHub
/// renders issues, pull requests (their descriptions, comments, review comments and replies,
/// review summaries) and discussions with every single newline as a line break, so text
/// written there keeps the lines its author typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingleNewline {
    /// A line break, as GitHub shows text written in a pull request or comment.
    LineBreak,
    /// A space joining the lines, as in a Markdown file.
    Space,
}
