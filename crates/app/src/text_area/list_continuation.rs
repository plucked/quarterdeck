use std::ops::Range;

use gpui::Context;
use qd_markdown::{InlineMark, InlineStyle, RichDocument, container_continuation};

use super::TextArea;
use super::break_edit::BreakEdit;
use super::markdown_format::code_delimiter;
use super::text_boundaries::{line_end, line_start};

/// `CommonMark` recognizes up to nine digits in an ordered list marker.
const LARGEST_LIST_NUMBER: u32 = 999_999_999;

impl TextArea {
    /// Performs a list split as one editing command so undo restores the original selection.
    /// A selection spanning rows is replaced as if deleted first, so the text after it starts
    /// the next item instead of trailing under this one as a lazy continuation.
    pub(super) fn continue_rich_list(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rich) = &self.markdown.rich else {
            return false;
        };
        // Source mode and code fences use ordinary Return.
        let selection = self.marked_range.as_ref().unwrap_or(&self.selected_range);
        let text = self.text();
        let row = line_start(text, selection.start);
        let end = line_end(text, selection.start);
        if touches_fence(rich, selection) {
            return false;
        }
        let Some(marker) = list_item_holding(rich, text, selection.start) else {
            return false;
        };
        let marker_row = line_start(text, marker.start);
        if selection.start < marker.end {
            return false;
        }

        // Retain quote and indentation levels. An outer list marker on the same line
        // becomes padding so the next nested item remains under the same parent.
        let container = container_continuation(&text[marker_row..marker.start]);
        let is_empty_item =
            selection.end <= end && row == marker_row && text[marker.end..end].trim().is_empty();
        let edit = if is_empty_item {
            leave_block(text, row..end, &container)
        } else {
            let next = next_marker(&text[marker.clone()]);
            split_item(rich, text, selection, &format!("\n{container}{next}"))
        };

        // Retain this precise caret when undo and redo replay the split.
        let caret = edit.source.start + edit.caret;
        self.markdown.pending.clear();
        self.replace(edit.source, &edit.replacement, cx);
        self.selected_range = caret..caret;
        self.finish_edit_selection();
        true
    }
}

/// The marker of the list item holding byte `offset` of `text`, as Return and Shift-Return
/// see it. A row below the item's marker row that holds only container markers (`> `) is a
/// blank line the parser counts into the item's span, but a line break there belongs to the
/// surrounding quote, so such a row is in no item.
pub(super) fn list_item_holding<'a>(
    rich: &'a RichDocument,
    text: &str,
    offset: usize,
) -> Option<&'a Range<usize>> {
    let marker = rich.blocks.list_item_at(offset)?;
    let row = line_start(text, offset);
    let is_markers_only = text[row..line_end(text, offset)]
        .chars()
        .all(|character| matches!(character, '>' | ' ' | '\t'));
    (row == line_start(text, marker.start) || !is_markers_only).then_some(marker)
}

/// Whether Return must leave the selection to the code block rules: inside a fence,
/// or across one, where the fence's own delimiters decide what the break becomes. A closed
/// code block ends with its closing delimiter: a caret right after it is past the block, so
/// the quote or list around it decides the break. An unclosed one runs to its block's end,
/// which a caret there is still in.
pub(super) fn touches_fence(rich: &RichDocument, selection: &Range<usize>) -> bool {
    rich.blocks.fences().iter().any(|fence| {
        let end = fence
            .closing
            .as_ref()
            .map_or(fence.outer.end, |closing| closing.end);
        match (selection.is_empty(), &fence.closing) {
            // A caret: from the opening delimiter to before the closing one's end.
            (true, Some(_)) => fence.outer.start <= selection.start && selection.start < end,
            (true, None) => fence.outer.start <= selection.start && selection.start <= end,
            // A selection: any overlap.
            (false, _) => selection.start < end && fence.outer.start < selection.end,
        }
    })
}

/// Leaves an empty list item or quote line: the row keeps only `container`, the markers of the
/// blocks around the one being left. A blank line in that container separates it from the
/// paragraph above, so what is typed next is not read as a lazy continuation of that paragraph.
pub(super) fn leave_block(text: &str, row: Range<usize>, container: &str) -> BreakEdit {
    let previous = text[..row.start]
        .strip_suffix('\n')
        .unwrap_or("")
        .rsplit('\n')
        .next()
        .unwrap_or("");
    // A line of only quote markers and spaces is already blank inside its container.
    let previous_is_blank = previous
        .chars()
        .all(|character| matches!(character, '>' | ' ' | '\t'));
    let replacement = if previous_is_blank {
        container.to_owned()
    } else {
        format!("{container}\n{container}")
    };
    BreakEdit {
        source: row,
        caret: replacement.len(),
        replacement,
    }
}

/// Advances a parsed ordered marker and opens a fresh task while retaining the writer's list syntax.
fn next_marker(marker: &str) -> String {
    let digits = marker.bytes().take_while(u8::is_ascii_digit).count();
    let mut next = String::new();
    if digits > 0 {
        let next_number = match marker[..digits].parse::<u32>() {
            Ok(number) if number < LARGEST_LIST_NUMBER => number + 1,
            _ => 1,
        };
        next.push_str(&next_number.to_string());
    }
    next.push_str(&marker[digits..].replace("[x]", "[ ]").replace("[X]", "[ ]"));
    if !next.ends_with([' ', '\t']) {
        next.push(' ');
    }
    next
}

/// Close each inline style on the old item and reopen it on the new one, preserving link targets.
fn split_item(
    rich: &RichDocument,
    text: &str,
    selection: &Range<usize>,
    separator: &str,
) -> BreakEdit {
    // Markdown emphasis cannot open or close against whitespace. Keep adjacent
    // spaces outside the split delimiters and the caret before any following spaces.
    let left = text[..selection.start].trim_end_matches([' ', '\t']).len();
    let right = text.len() - text[selection.end..].trim_start_matches([' ', '\t']).len();
    let left = if rich
        .marks
        .iter()
        .any(|mark| mark.inner.start < left && selection.start <= mark.inner.end)
    {
        left
    } else {
        selection.start
    };
    let right = if rich
        .marks
        .iter()
        .any(|mark| mark.inner.start <= selection.end && right < mark.inner.end)
    {
        right
    } else {
        selection.end
    };
    let mut cut = left..right;
    let displayed = rich.visible_range(&cut);

    // Close the innermost formatting first. Drop empty spans on the old item.
    let mut replacement = String::new();
    for mark in rich
        .marks
        .iter()
        .rev()
        .filter(|mark| mark.outer.start < left && left < mark.outer.end)
    {
        if displayed.start <= rich.visible(mark.inner.start) {
            cut.start = cut.start.min(mark.outer.start);
        } else if mark.style == InlineStyle::CODE {
            let content = &text[mark.inner.start..left.min(mark.inner.end)];
            cut.start = mark.outer.start;
            replacement.push_str(&code_fragment(content, mark, text).0);
        } else {
            replacement.push_str(&text[mark.inner.end..mark.outer.end]);
        }
    }
    replacement.push_str(&text[left..selection.start]);
    replacement.push_str(separator);
    let before_spaces = replacement.len();
    replacement.push_str(&text[selection.end..right]);
    let mut right_content_len = 0;

    // Reopen remaining spans from the outside in, including their original link destinations.
    for mark in rich
        .marks
        .iter()
        .filter(|mark| mark.outer.start < right && right < mark.outer.end)
    {
        if displayed.end >= rich.visible(mark.inner.end) {
            cut.end = cut.end.max(mark.outer.end);
        } else if mark.style == InlineStyle::CODE {
            let content = &text[right.max(mark.inner.start)..mark.inner.end];
            let (fragment, opening_len) = code_fragment(content, mark, text);
            cut.end = mark.outer.end;
            right_content_len = fragment.len() - opening_len;
            replacement.push_str(&fragment);
        } else {
            replacement.push_str(&text[mark.outer.start..mark.inner.start]);
        }
    }
    let caret = if right > selection.end {
        before_spaces
    } else {
        replacement.len() - right_content_len
    };
    BreakEdit {
        source: cut,
        replacement,
        caret,
    }
}

/// Encode each surviving code span independently. Splitting a literal backtick run
/// can change both its required delimiter width and its need for surrounding spaces.
fn code_fragment(content: &str, mark: &InlineMark, text: &str) -> (String, usize) {
    let previous_width = text[mark.outer.start..mark.inner.start]
        .bytes()
        .take_while(|byte| *byte == b'`')
        .count();
    let ticks = code_delimiter(content, previous_width);
    let padding = if content.starts_with('`')
        || content.ends_with('`')
        || (content.starts_with(' ') && content.ends_with(' ') && !content.trim().is_empty())
    {
        " "
    } else {
        ""
    };
    (
        format!("{ticks}{padding}{content}{padding}{ticks}"),
        ticks.len() + padding.len(),
    )
}
