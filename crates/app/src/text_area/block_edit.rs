use std::ops::Range;

use qd_markdown::{BlockFormat, RichDocument};

/// What a block command does to the rows it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockChange {
    /// Adds (or converts to) this format's prefix.
    Applied(BlockFormat),
    /// Removes the format's prefix.
    Removed,
}

/// Whether a selection boundary standing exactly where a separating blank line goes ends up
/// after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoundaryAtSeparator {
    /// The boundary is the start of the row below the blank line: it moves with that row.
    MovesPast,
    /// The boundary ends the rows above (a selection ending at column zero): it stays there.
    StaysBefore,
}

/// A blank line inserted into the marked text, at a row start.
struct Separator {
    at: usize,
    line: String,
    boundary: BoundaryAtSeparator,
}

/// One replacement carrying out a block command (quote, list, heading) as one undo step, with
/// the selection to restore over the same passage.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct BlockEdit {
    pub(super) range: Range<usize>,
    pub(super) replacement: String,
    pub(super) selection: Range<usize>,
}

impl BlockEdit {
    /// Plans the marker `edits` (sorted, non-overlapping) to `source`, made by `change` on the
    /// rows from `rows.start` to `rows.end` (the end of the last row's text), keeping `selection`.
    ///
    /// In `CommonMark` an ordinary line directly below a quoted or listed line is a lazy
    /// continuation of it: inside the block, though nothing on the line shows that. So when the
    /// change leaves the row below the last touched row lazy (a format applied above it), or the
    /// first touched row lazy under the row above (a format removed from the end of a block), a
    /// blank line goes before it, carrying the container markers it does have. The row below is
    /// checked in the text with the first row's blank line in it, so a blank line goes only
    /// where the result would otherwise hold a lazy line. A prefix added to
    /// a row under a paragraph that the parser does not read as one (an empty `- ` is a setext
    /// underline there, an empty `1. ` plain text) gets a blank line above it too.
    pub(super) fn plan(
        source: &str,
        edits: &[(Range<usize>, String)],
        rows: Range<usize>,
        change: BlockChange,
        selection: &Range<usize>,
    ) -> Option<Self> {
        let (first, last) = (edits.first()?, edits.last()?);

        // The marker edits alone, and the parse of their result.
        let mut marked = String::with_capacity(source.len() + 16);
        let mut cursor = 0;
        for (marker, insert) in edits {
            marked.push_str(&source[cursor..marker.start]);
            marked.push_str(insert);
            cursor = marker.end;
        }
        marked.push_str(&source[cursor..]);
        let rich = RichDocument::parse(&marked);

        // The blank lines that keep the touched rows apart from their neighbours. Every edit
        // lies within the touched rows, so the first row starts where it did, and the row below
        // the last one moved by the whole change in length.
        let above =
            first_row_separator(source, &marked, &rich, rows.start, change).map(|line| Separator {
                at: rows.start,
                line,
                boundary: BoundaryAtSeparator::MovesPast,
            });
        let next_row = (rows.end < source.len())
            .then(|| marked.len() - (source.len() - rows.end - 1))
            .filter(|next| !marked[*next..].starts_with('\n'));
        // The row below is checked in the text as it will be: a blank line above the touched
        // rows can end the block that row would trail in, so it needs none of its own then.
        let below = next_row.and_then(|next| {
            let line = match &above {
                None => lazy_row_separator(&rich, &marked, next),
                Some(above) => {
                    let mut separated = marked.clone();
                    separated.insert_str(above.at, &above.line);
                    let parsed = RichDocument::parse(&separated);
                    lazy_row_separator(&parsed, &separated, next + above.line.len())
                }
            }?;
            Some(Separator {
                at: next,
                line,
                boundary: BoundaryAtSeparator::StaysBefore,
            })
        });
        let separators = above.into_iter().chain(below).collect::<Vec<_>>();

        // Insert them from the back, so earlier positions hold, and map the selection through
        // the marker edits, then the blank lines.
        let mut text = marked;
        for separator in separators.iter().rev() {
            text.insert_str(separator.at, &separator.line);
        }
        let map = |offset: usize| {
            let marked = remap(offset, edits);
            marked
                + separators
                    .iter()
                    .filter(|separator| match marked.cmp(&separator.at) {
                        std::cmp::Ordering::Greater => true,
                        std::cmp::Ordering::Equal => {
                            separator.boundary == BoundaryAtSeparator::MovesPast
                        }
                        std::cmp::Ordering::Less => false,
                    })
                    .map(|separator| separator.line.len())
                    .sum::<usize>()
        };

        // One replacement from the first change to the last, in source offsets.
        let start = match separators.first() {
            Some(separator) if separator.boundary == BoundaryAtSeparator::MovesPast => {
                first.0.start.min(rows.start)
            }
            _ => first.0.start,
        };
        let end = match separators.last() {
            Some(separator) if separator.boundary == BoundaryAtSeparator::StaysBefore => {
                rows.end + 1
            }
            _ => last.0.end,
        };
        Some(Self {
            replacement: text[start..text.len() - (source.len() - end)].to_owned(),
            range: start..end,
            selection: map(selection.start)..map(selection.end),
        })
    }
}

/// The blank line a change needs before its first touched row, if any.
fn first_row_separator(
    source: &str,
    marked: &str,
    rich: &RichDocument,
    row: usize,
    change: BlockChange,
) -> Option<String> {
    match change {
        // Removed from the end of a block: the row would trail under the row above.
        BlockChange::Removed => lazy_row_separator(rich, marked, row),
        // Added under a paragraph line but not read as a block of its own.
        BlockChange::Applied(format) => {
            let above = source[..row].strip_suffix('\n')?.rsplit('\n').next()?;
            let is_code = rich
                .blocks
                .fences()
                .iter()
                .any(|fence| fence.outer.start <= row && row <= fence.outer.end);
            (rich.blocks.prefix(row, format).is_none() && !above.trim().is_empty() && !is_code)
                .then(|| "\n".to_owned())
        }
    }
}

/// The blank line that keeps the row starting at `row` of `text` (parsed as `rich`) out of the
/// block above, when that row is a lazy line there.
fn lazy_row_separator(rich: &RichDocument, text: &str, row: usize) -> Option<String> {
    rich.blocks
        .lazy_line(row)
        .map(|lazy| blank_line(&text[lazy.row..lazy.markers_end]))
}

/// A blank line inside the containers whose markers a row carries (`>` for `> `), so it ends
/// the paragraph above without leaving them.
fn blank_line(markers: &str) -> String {
    format!("{}\n", markers.trim_end())
}

/// Translates an original source boundary through sorted, nonoverlapping replacements.
fn remap(offset: usize, edits: &[(Range<usize>, String)]) -> usize {
    let mut mapped = offset;
    for (marker, insert) in edits {
        if offset < marker.start {
            break;
        }
        mapped -= offset.min(marker.end) - marker.start;
        mapped += insert.len();
    }
    mapped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Applies a planned edit to `source` and returns the text with the selection marked by `|`.
    fn carry_out(source: &str, edit: &BlockEdit) -> String {
        let mut text = source.to_owned();
        text.replace_range(edit.range.clone(), &edit.replacement);
        text.insert(edit.selection.end, '|');
        if edit.selection.start < edit.selection.end {
            text.insert(edit.selection.start, '|');
        }
        text
    }

    /// A quote applied above an ordinary line ends with a blank line; the selection ending at
    /// the next row's start stays before it.
    #[test]
    fn applied_prefix_separates_the_line_below() {
        let source = "a\nb";
        let edit = BlockEdit::plan(
            source,
            &[(0..0, "> ".to_owned())],
            0..1,
            BlockChange::Applied(BlockFormat::Quote),
            &(0..2),
        )
        .unwrap();
        assert_eq!(edit.range, 0..2);
        assert_eq!(carry_out(source, &edit), "> |a\n|\nb");
    }

    /// Removing a quote from a block's last row keeps it out of the block with a blank line,
    /// and a caret at the row's start moves with the row.
    #[test]
    fn removed_prefix_separates_the_row_from_the_block_above() {
        let source = "> a\n> b";
        let edit = BlockEdit::plan(
            source,
            &[(4..6, String::new())],
            4..7,
            BlockChange::Removed,
            &(6..6),
        )
        .unwrap();
        assert_eq!(carry_out(source, &edit), "> a\n\n|b");

        // Inside an outer quote the blank line keeps the outer marker.
        let source = "> > a\n> > b";
        let edit = BlockEdit::plan(
            source,
            &[(8..10, String::new())],
            6..11,
            BlockChange::Removed,
            &(10..10),
        )
        .unwrap();
        assert_eq!(carry_out(source, &edit), "> > a\n>\n> |b");
    }

    /// An empty list item under a paragraph would be a setext underline or plain text.
    #[test]
    fn empty_items_under_a_paragraph_get_their_own_block() {
        for (insert, format) in [("- ", BlockFormat::Bullets), ("1. ", BlockFormat::Numbered)] {
            let source = "a\n";
            let edit = BlockEdit::plan(
                source,
                &[(2..2, insert.to_owned())],
                2..2,
                BlockChange::Applied(format),
                &(2..2),
            )
            .unwrap();
            assert_eq!(carry_out(source, &edit), format!("a\n\n{insert}|"));
        }
    }

    /// Nothing is added where no line is glued: a blank line below, the end of the text, or a
    /// line that starts its own block.
    #[test]
    fn rows_already_apart_stay_as_they_are() {
        for source in ["a\n\nb", "a", "a\n# b", "a\n> b"] {
            let edit = BlockEdit::plan(
                source,
                &[(0..0, "- ".to_owned())],
                0..1,
                BlockChange::Applied(BlockFormat::Bullets),
                &(0..0),
            )
            .unwrap();
            assert_eq!(edit.replacement, "- ", "{source:?}");
        }
    }
}
