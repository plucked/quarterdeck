use pulldown_cmark::Options;

/// The Markdown extensions GitHub applies to comments and descriptions: tables, strikethrough
/// and task lists. The Preview (`MarkdownDocument::parse`) parses with them, and so does the
/// scan that finds where quotes and list items end (`BlockContainers::scan`), so the editor's
/// lazy lines agree with what the Preview shows inside a quote or item.
pub(crate) const GITHUB_PARSER_OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);
