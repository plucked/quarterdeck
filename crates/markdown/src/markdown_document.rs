use crate::document_builder::DocumentBuilder;
use crate::{MarkdownBlock, SingleNewline};

/// A parsed Markdown text: its blocks, ready to render.
///
/// Parsing never fails; anything the model does not cover (raw HTML,
/// footnote definitions) degrades to plain text or is dropped.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MarkdownDocument {
    blocks: Vec<MarkdownBlock>,
}

impl MarkdownDocument {
    /// Parses GitHub-flavored Markdown: `CommonMark` plus tables,
    /// strikethrough, task lists and bare web URLs as links. Raw HTML keeps only its text and `<br>`
    /// line breaks; images become links labeled with their alt text. A single newline inside a
    /// paragraph becomes `single_newline`: a line break for text GitHub shows in a pull request
    /// or comment, a space for anything else.
    pub fn parse(source: &str, single_newline: SingleNewline) -> Self {
        Self {
            blocks: DocumentBuilder::build(source, single_newline),
        }
    }

    pub fn blocks(&self) -> &[MarkdownBlock] {
        &self.blocks
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}
