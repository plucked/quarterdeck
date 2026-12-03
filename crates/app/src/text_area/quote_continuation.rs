use std::ops::Range;

use gpui::Context;
use qd_markdown::{RichDocument, container_continuation};

use super::TextArea;
use super::break_edit::BreakEdit;
use super::list_continuation::{leave_block, list_item_holding, touches_fence};
use super::text_boundaries::{line_end, line_start};

/// Which key asked for the line break.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LineBreakKey {
    /// Return: continues the quote, or leaves it on a row holding only its markers.
    Return,
    /// Shift-Return: always continues the quote on a new line.
    ShiftReturn,
}

/// What the row holding the caret has after its quote markers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QuoteRowContent {
    /// Only the markers (and spaces): the writer is done quoting.
    MarkersOnly,
    /// Text after the markers, or a selection reaching past this row.
    Text,
}

/// What a line break inside a quote writes. In `CommonMark` a bare newline after a quoted
/// line would be a lazy continuation, inside the quote yet shown without its bar, so both
/// cases write the markers that make the next line say where it is.
#[derive(Debug, PartialEq, Eq)]
enum QuoteBreak {
    /// Break the line and repeat the row's quote markers (all levels) on the new one.
    Continue { prefix: String },
    /// Replace the row with the markers of the quotes around the innermost one: one level out.
    Leave { row: Range<usize>, outer: String },
}

impl QuoteBreak {
    /// Decides the break for `selection` in `text`, or `None` when the quote rules do not
    /// apply: no quote marker on the selection's first row, the caret within those markers,
    /// or a code block involved (its own rules prefix new lines).
    fn decide(
        rich: &RichDocument,
        text: &str,
        selection: &Range<usize>,
        key: LineBreakKey,
    ) -> Option<Self> {
        if touches_fence(rich, selection) {
            return None;
        }
        // The row's quote markers: the deepest decides where content starts and which level a
        // Return on an empty row leaves.
        let row = line_start(text, selection.start);
        let innermost = rich
            .blocks
            .quote_markers(row)
            .max_by_key(|marker| marker.start)?
            .clone();
        if selection.start < innermost.end {
            return None;
        }
        let end = line_end(text, selection.start);
        let content = if selection.end <= end && text[innermost.end..end].trim().is_empty() {
            QuoteRowContent::MarkersOnly
        } else {
            QuoteRowContent::Text
        };
        Some(match (key, content) {
            (LineBreakKey::Return, QuoteRowContent::MarkersOnly) => Self::Leave {
                row: row..end,
                outer: container_continuation(&text[row..innermost.start]),
            },
            (LineBreakKey::Return | LineBreakKey::ShiftReturn, _) => Self::Continue {
                prefix: container_continuation(&text[row..innermost.end]),
            },
        })
    }

    /// The replacement in `text` that carries out this break over `selection`.
    fn edit(self, text: &str, selection: &Range<usize>) -> BreakEdit {
        match self {
            Self::Continue { prefix } => {
                let replacement = format!("\n{prefix}");
                BreakEdit {
                    source: selection.clone(),
                    caret: replacement.len(),
                    replacement,
                }
            }
            Self::Leave { row, outer } => leave_block(text, row, &outer),
        }
    }
}

impl TextArea {
    /// Return or Shift-Return on a quoted row in Rich text: writes the break with the row's
    /// quote markers, or leaves the quote from a row holding only them. One undo step.
    /// Returns whether it handled the key.
    pub(super) fn continue_rich_quote(
        &mut self,
        key: LineBreakKey,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(rich) = &self.markdown.rich else {
            return false;
        };
        let selection = self
            .marked_range
            .clone()
            .unwrap_or_else(|| self.selected_range.clone());
        let Some(decision) = QuoteBreak::decide(rich, self.text(), &selection, key) else {
            return false;
        };
        let edit = decision.edit(self.text(), &selection);

        // Retain this precise caret when undo and redo replay the break.
        let caret = edit.source.start + edit.caret;
        self.markdown.pending.clear();
        self.replace(edit.source, &edit.replacement, cx);
        self.selected_range = caret..caret;
        self.finish_edit_selection();
        true
    }

    /// Whether the selection starts inside a rich list item, where Shift-Return keeps its
    /// plain line break (a deliberate continuation of the item's text). A row of only quote
    /// markers below the item's row is in the quote, not the item.
    pub(super) fn is_in_rich_list_item(&self) -> bool {
        let selection = self.marked_range.as_ref().unwrap_or(&self.selected_range);
        self.markdown
            .rich
            .as_ref()
            .is_some_and(|rich| list_item_holding(rich, self.text(), selection.start).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decides the break for a caret (or selection) in `text` written as `before|after`.
    fn decide(marked: &str, key: LineBreakKey) -> Option<QuoteBreak> {
        let caret = marked.find('|').unwrap();
        let text = marked.replace('|', "");
        let rich = RichDocument::parse(&text);
        QuoteBreak::decide(&rich, &text, &(caret..caret), key)
    }

    /// A quoted row continues with all its levels; an empty one leaves one level.
    #[test]
    fn quote_rows_continue_or_leave_one_level() {
        let continue_with = |prefix: &str| {
            Some(QuoteBreak::Continue {
                prefix: prefix.to_owned(),
            })
        };
        assert_eq!(decide("> ab|cd", LineBreakKey::Return), continue_with("> "));
        assert_eq!(
            decide("> > a|", LineBreakKey::Return),
            continue_with("> > ")
        );
        assert_eq!(decide(">a|", LineBreakKey::Return), continue_with(">"));
        assert_eq!(
            decide("> |", LineBreakKey::ShiftReturn),
            continue_with("> ")
        );
        assert_eq!(
            decide("> > a\n> > |", LineBreakKey::Return),
            Some(QuoteBreak::Leave {
                row: 6..10,
                outer: "> ".to_owned()
            })
        );
        assert_eq!(
            decide("> a\n>|", LineBreakKey::Return),
            Some(QuoteBreak::Leave {
                row: 4..5,
                outer: String::new()
            })
        );
    }

    /// Plain rows, carets inside the markers, lazy lines and code keep their own rules.
    #[test]
    fn other_rows_are_not_quote_breaks() {
        for marked in ["plain|", "|> a", "> a\nlazy|", "> ```\n> co|de\n> ```"] {
            assert_eq!(decide(marked, LineBreakKey::Return), None, "{marked:?}");
        }
    }
}
