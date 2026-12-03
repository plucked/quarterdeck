use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use crate::LazyLine;
use crate::github_parser_options::GITHUB_PARSER_OPTIONS;

/// Columns between tab stops, as `CommonMark` counts indentation.
const TAB_STOP: usize = 4;
/// Spaces `CommonMark` allows before a quote marker.
const MAX_QUOTE_INDENT: usize = 3;
/// Spaces after a list marker that still start the content; more make it indented code,
/// whose item content then starts one space after the marker.
const MAX_ITEM_PADDING: usize = 4;

/// What a container block asks of every later line inside it.
#[derive(Clone, Copy, Debug)]
enum ContainerKind {
    /// A `>` marker (after at most three spaces), then an optional space.
    Quote,
    /// Indentation up to the column where the item's content starts.
    Item { content_column: usize },
}

/// A quote or list item the parser opened, with its source range.
struct BlockContainer {
    range: Range<usize>,
    /// Where its content starts on its first row: after `> ` or the item's marker and padding.
    content_start: usize,
    kind: ContainerKind,
}

/// The quotes and list items of a document, recorded from the parser's events, so the lines
/// inside them can be checked for the markers they carry.
#[derive(Default)]
pub(crate) struct BlockContainers {
    /// In the order the parser opened them: outer blocks before the blocks inside them.
    containers: Vec<BlockContainer>,
}

impl BlockContainers {
    /// The quotes and list items of `source` as the Preview's parser reads them, with GitHub's
    /// tables on: a table ends a quote or item at its first row without the container's
    /// marker, where a paragraph would take that row in lazily.
    pub(crate) fn scan(source: &str) -> Self {
        let mut containers = Self::default();
        for (event, range) in Parser::new_ext(source, GITHUB_PARSER_OPTIONS).into_offset_iter() {
            containers.record(&event, &range, source);
        }
        containers
    }

    /// Records a quote or list item that `event` opens; other events are ignored.
    pub(crate) fn record(&mut self, event: &Event<'_>, outer: &Range<usize>, source: &str) {
        let (kind, content_start) = match event {
            Event::Start(Tag::BlockQuote(_)) => (
                ContainerKind::Quote,
                quote_content_start(source, outer.start),
            ),
            Event::Start(Tag::Item) => {
                let content = ItemContent::of(source, outer.start);
                (
                    ContainerKind::Item {
                        content_column: content.column,
                    },
                    content.start,
                )
            }
            _ => return,
        };
        self.containers.push(BlockContainer {
            range: outer.clone(),
            content_start,
            kind,
        });
    }

    /// Every line inside a quote or list item that lacks a marker or the indentation one of
    /// them asks for: the parser reads such a line as a lazy continuation of the paragraph
    /// above, since anything else would have closed the block. Blank lines are left out.
    ///
    /// One walk over the rows with the containers open at each: the containers come in the
    /// order the parser opened them (by start), so each is opened and closed once, and the work
    /// grows with the text, not with rows times containers.
    pub(crate) fn lazy_lines(&self, source: &str) -> Vec<LazyLine> {
        let mut lazy_lines = Vec::new();
        // The containers around the current row, outermost first, and those not reached yet.
        let mut open: Vec<&BlockContainer> = Vec::new();
        let mut unopened = self.containers.iter().peekable();
        for (newline, _) in source.match_indices('\n') {
            let row = newline + 1;
            // Open the blocks that start before this row, then drop those that end before it:
            // a row strictly inside a container is checked, its first row opens it.
            while let Some(container) = unopened.next_if(|container| container.range.start < row) {
                open.push(container);
            }
            open.retain(|container| row < container.range.end);
            lazy_lines.extend(lazy_line_at(source, row, &open));
        }
        lazy_lines
    }
}

/// The lazy line starting at `row`, if it lacks a marker or the indentation one of the
/// containers `around` it (outermost first) asks for.
fn lazy_line_at(source: &str, row: usize, around: &[&BlockContainer]) -> Option<LazyLine> {
    let innermost = around.last()?;
    let line_end = source[row..]
        .find('\n')
        .map_or(source.len(), |end| row + end);
    let markers = carried_markers(
        &source[row..line_end],
        around.iter().map(|container| container.kind),
    )?;
    // The innermost block's first row, up to its content, shows where the line sits.
    let opening_row = source[..innermost.range.start]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    Some(LazyLine {
        row,
        markers_end: row + markers,
        opening: opening_row..innermost.content_start,
    })
}

/// How far a line's container markers reach when it lacks one the `containers` (outermost
/// first) ask for: the byte length of the markers it does carry. `None` when it carries all
/// of them, or when nothing follows the markers it carries (a blank line).
fn carried_markers(line: &str, containers: impl Iterator<Item = ContainerKind>) -> Option<usize> {
    let mut cursor = LineCursor::default();
    for kind in containers {
        let before = cursor;
        let carried = match kind {
            ContainerKind::Quote => cursor.take_quote_marker(line),
            ContainerKind::Item { content_column } => cursor.take_indent_to(line, content_column),
        };
        if !carried {
            return (!line[before.byte..].trim().is_empty()).then_some(before.byte);
        }
    }
    None
}

/// A position in a line, as a byte offset and the column it stands at (tabs expanded).
#[derive(Clone, Copy, Default)]
struct LineCursor {
    byte: usize,
    column: usize,
}

impl LineCursor {
    /// Steps over one space or tab, if the line has one here.
    fn take_space(&mut self, line: &str) -> bool {
        match line.as_bytes().get(self.byte) {
            Some(b' ') => self.column += 1,
            Some(b'\t') => self.column = (self.column / TAB_STOP + 1) * TAB_STOP,
            _ => return false,
        }
        self.byte += 1;
        true
    }

    /// Steps over a quote marker (at most three spaces, `>`, an optional space); stays put
    /// when the line has none here.
    fn take_quote_marker(&mut self, line: &str) -> bool {
        let start = *self;
        while self.column - start.column < MAX_QUOTE_INDENT
            && line.as_bytes().get(self.byte) == Some(&b' ')
        {
            self.take_space(line);
        }
        if line.as_bytes().get(self.byte) != Some(&b'>') {
            *self = start;
            return false;
        }
        self.byte += 1;
        self.column += 1;
        self.take_space(line);
        true
    }

    /// Steps over indentation up to `column`; stays put when the line is indented less.
    fn take_indent_to(&mut self, line: &str, column: usize) -> bool {
        let start = *self;
        while self.column < column {
            if !self.take_space(line) {
                *self = start;
                return false;
            }
        }
        true
    }
}

/// Where a quote's content starts: after its `>` and the optional space that follows it.
fn quote_content_start(source: &str, quote_start: usize) -> usize {
    let marker = source[quote_start..]
        .find('>')
        .map_or(quote_start, |offset| quote_start + offset + 1);
    marker + usize::from(source[marker..].starts_with([' ', '\t']))
}

/// Where a list item's content starts: the marker, then one to four spaces (one when more,
/// or none, follow).
struct ItemContent {
    /// The column, counted from the start of the item's row, tabs expanded.
    column: usize,
    /// The source offset on the item's row (its end when the row has no content).
    start: usize,
}

impl ItemContent {
    fn of(source: &str, marker_start: usize) -> Self {
        let row = source[..marker_start]
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let raw = &source[marker_start..];
        let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match digits {
            0 => 1,
            _ => digits + 1,
        };
        let spaces = raw[marker..]
            .bytes()
            .take_while(|byte| *byte == b' ')
            .count();
        let padding = match spaces {
            1..=MAX_ITEM_PADDING => spaces,
            _ => 1,
        };
        Self {
            column: column_after(&source[row..marker_start]) + marker + padding,
            start: marker_start + marker + padding.min(spaces),
        }
    }
}

/// The column a line's text reaches after `prefix`, tabs expanded to their stops.
fn column_after(prefix: &str) -> usize {
    prefix.chars().fold(0, |column, character| match character {
        '\t' => (column / TAB_STOP + 1) * TAB_STOP,
        _ => column + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lazy lines of `source` as (line text, the markers it carries).
    fn lazy(source: &str) -> Vec<(&str, &str)> {
        BlockContainers::scan(source)
            .lazy_lines(source)
            .into_iter()
            .map(|line| {
                let end = source[line.row..]
                    .find('\n')
                    .map_or(source.len(), |end| line.row + end);
                (&source[line.row..end], &source[line.row..line.markers_end])
            })
            .collect()
    }

    /// Lines without a quote's marker or an item's indentation are lazy, with the markers
    /// they do carry.
    #[test]
    fn lines_missing_markers_are_lazy() {
        assert_eq!(lazy("> a\nb"), [("b", "")]);
        assert_eq!(lazy("> > a\n> b"), [("> b", "> ")]);
        assert_eq!(lazy("- a\nb"), [("b", "")]);
        assert_eq!(lazy("> - a\n> b"), [("> b", "> ")]);
        assert_eq!(lazy("- a\n  - b\n  c"), [("  c", "  ")]);
        assert_eq!(lazy("- [ ] a\nb"), [("b", "")]);
        assert_eq!(lazy("10. a\n    b\n   c"), [("   c", "")]);
        assert_eq!(lazy("> a\nb\nc"), [("b", ""), ("c", "")]);
        // Pipes without a delimiter row are a paragraph, which takes the row in lazily.
        assert_eq!(lazy("> | a | b |\n| c | d |"), [("| c | d |", "")]);
    }

    /// Explicit continuations, blank lines and text after a block are not lazy.
    #[test]
    fn written_out_lines_are_not_lazy() {
        for source in [
            "> a\n> b",
            "> a\n>\n> b",
            "- a\n  b",
            "- a\n\n  b",
            "- a\n\nb",
            "> a\n\nb",
            "> - a\n>   b",
            "- > a\n  > b",
            "1. a\n2. b",
            "> ```\n> code\n> ```\nafter",
            "a\nb",
            "> | a | b |\n> |---|---|\n| c | d |",
            "- | a |\n  |---|\n| c |",
        ] {
            assert_eq!(lazy(source), [], "{source:?}");
        }
    }

    /// A long quoted list finds every lazy line under its items, and only those: rows carrying
    /// the quote marker but not the item's indentation, and rows carrying nothing.
    #[test]
    fn long_quoted_lists_find_every_lazy_line() {
        // Set up: 4,000 quoted items, a lazy line under every tenth, a bare one every hundredth.
        let mut source = String::new();
        let mut expected = Vec::new();
        for index in 0..4_000 {
            let item = format!("> - item {index}\n>   indented {index}\n");
            source.push_str(&item);
            if index % 10 == 0 {
                let line = format!("> lazy {index}");
                source.push_str(&line);
                source.push('\n');
                expected.push((line, "> ".to_owned()));
            }
            if index % 100 == 0 {
                let line = format!("bare {index}");
                source.push_str(&line);
                source.push('\n');
                expected.push((line, String::new()));
            }
        }

        // Expect exactly those lines, in source order, with the markers each carries.
        let found = lazy(&source)
            .into_iter()
            .map(|(line, markers)| (line.to_owned(), markers.to_owned()))
            .collect::<Vec<_>>();
        assert_eq!(found.len(), 440);
        assert_eq!(found, expected);
    }
}
