use std::ops::Range;

use gpui::Context;
use qd_markdown::{BlockFormat, RichDocument};

use super::TextArea;
use super::block_edit::{BlockChange, BlockEdit};
use super::markdown_format::MarkdownFormat;
use super::text_boundaries::{line_end, line_start};

impl MarkdownFormat {
    pub(super) fn block_format(self) -> Option<BlockFormat> {
        Some(match self {
            Self::Heading => BlockFormat::Heading,
            Self::Quote => BlockFormat::Quote,
            Self::Bullets => BlockFormat::Bullets,
            Self::Numbered => BlockFormat::Numbered,
            Self::Checklist => BlockFormat::Checklist,
            _ => return None,
        })
    }

    /// The Markdown prefix this block format writes on the `number`th touched row.
    fn block_prefix(self, number: usize) -> Option<String> {
        Some(match self {
            Self::Heading => "### ".to_owned(),
            Self::Quote => "> ".to_owned(),
            Self::Bullets => "- ".to_owned(),
            Self::Checklist => "- [ ] ".to_owned(),
            Self::Numbered => format!("{number}. "),
            _ => return None,
        })
    }
}

fn is_list(format: MarkdownFormat) -> bool {
    matches!(
        format,
        MarkdownFormat::Bullets | MarkdownFormat::Numbered | MarkdownFormat::Checklist
    )
}

/// Where `format`'s prefix goes on a row that has none of its kind: a quote marker at the
/// row's start, quoting the whole row with its markers; a list marker after the row's quote
/// markers, so the new item stays in its quote; a heading after every block marker on the
/// row, so it stays in its quote and item.
fn prefix_insertion(rich: &RichDocument, row: usize, format: MarkdownFormat) -> usize {
    match format {
        MarkdownFormat::Quote => row,
        MarkdownFormat::Heading => rich.blocks.content_start(row),
        _ => rich
            .blocks
            .quote_markers(row)
            .map(|marker| marker.end)
            .max()
            .unwrap_or(row),
    }
}

/// Source lines touched by the selection. A selection ending at column zero skips the following row.
fn touched_rows(text: &str, selection: &Range<usize>) -> impl Iterator<Item = usize> {
    let start = line_start(text, selection.start);
    std::iter::once(start).chain(
        text[start..selection.end]
            .match_indices('\n')
            .map(move |(offset, _)| start + offset + 1)
            .filter(move |offset| *offset < selection.end),
    )
}

/// Controls and clipboard metadata depend on whether this selection edits literal Markdown.
enum RichFormatContext {
    Prose,
    InlineCode,
    CodeBlock,
    ProtectedFence,
}

impl TextArea {
    fn rich_format_context(&self) -> RichFormatContext {
        let Some(rich) = self.markdown.rich.as_ref() else {
            return RichFormatContext::Prose;
        };
        let selection = &self.selected_range;
        if let Some(fence) = rich.blocks.fences().iter().find(|fence| {
            if selection.is_empty() {
                fence.code.start <= selection.start && selection.start <= fence.code.end
            } else {
                selection.start < fence.outer.end && fence.outer.start < selection.end
            }
        }) {
            if !fence.suggestion
                && fence.outer.start <= selection.start
                && selection.end <= fence.outer.end
            {
                return RichFormatContext::CodeBlock;
            }
            return RichFormatContext::ProtectedFence;
        }
        if rich.marks.iter().any(|mark| {
            mark.style == qd_markdown::InlineStyle::CODE
                && mark.inner.start <= selection.start
                && selection.end <= mark.inner.end
        }) {
            return RichFormatContext::InlineCode;
        }
        RichFormatContext::Prose
    }

    /// Rich clipboard metadata carries source markup. Inside code the clipboard's plain
    /// representation is the proposed text.
    pub(super) fn accepts_rich_paste(&self) -> bool {
        self.markdown.rich.is_some()
            && matches!(self.rich_format_context(), RichFormatContext::Prose)
    }

    /// The active code control can unwrap ordinary code. GitHub suggestions retain their fence.
    pub(super) fn allows_rich_format(&self, format: MarkdownFormat) -> bool {
        match self.rich_format_context() {
            RichFormatContext::Prose => true,
            RichFormatContext::InlineCode => format == MarkdownFormat::Code,
            RichFormatContext::CodeBlock => format == MarkdownFormat::CodeBlock,
            RichFormatContext::ProtectedFence => false,
        }
    }

    pub(super) fn rich_block_active(&self, format: MarkdownFormat) -> bool {
        let Some(rich) = &self.markdown.rich else {
            return false;
        };
        if format == MarkdownFormat::CodeBlock {
            return rich
                .blocks
                .enclosing_fence(&self.selected_range)
                .is_some_and(|fence| !fence.suggestion);
        }
        touched_rows(self.text(), &self.selected_range).all(|row| {
            format
                .block_format()
                .and_then(|kind| rich.blocks.prefix(row, kind))
                .is_some()
        })
    }

    /// Toggle an existing block off or apply the requested format to unformatted lines.
    /// A code suggestion retains its original fence and literal replacement text.
    pub(super) fn toggle_rich_block(
        &mut self,
        format: MarkdownFormat,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(rich) = &self.markdown.rich else {
            return false;
        };
        let selection = self.selected_range.clone();
        if matches!(format, MarkdownFormat::CodeBlock)
            && let Some(fence) = rich.blocks.enclosing_fence(&selection)
        {
            if !fence.suggestion {
                let cuts = vec![
                    (fence.outer.start..fence.code.start, String::new()),
                    (fence.code.end..fence.outer.end, String::new()),
                ];
                let text = self.text();
                let rows = [
                    line_start(text, fence.outer.start),
                    line_start(text, fence.outer.end.saturating_sub(1)),
                ];
                self.edit_block_markers(&cuts, &rows, BlockChange::Removed, cx);
            }
            return true;
        }
        if format == MarkdownFormat::CodeBlock {
            return false; // Normal insertion already chooses a fence longer than the selected code.
        }
        let Some(kind) = format.block_format() else {
            return false;
        };
        let remove = self.rich_block_active(format);
        let rows = touched_rows(self.text(), &selection).collect::<Vec<_>>();
        let edits = rows
            .iter()
            .enumerate()
            .filter_map(|(index, &row)| {
                if let Some(existing) = rich.blocks.prefix(row, kind) {
                    return remove.then(|| (existing.clone(), String::new()));
                }
                let marker = if is_list(format) {
                    rich.blocks.list_prefix(row).cloned()
                } else {
                    None
                };
                let insertion = prefix_insertion(rich, row, format);
                Some((
                    marker.unwrap_or(insertion..insertion),
                    format.block_prefix(index + 1)?,
                ))
            })
            .collect::<Vec<_>>();
        let change = if remove {
            BlockChange::Removed
        } else {
            BlockChange::Applied(kind)
        };
        self.edit_block_markers(&edits, &rows, change, cx);
        true
    }

    /// Adds `format`'s prefix to every touched row of the Markdown source (the Markdown tab,
    /// plain notes), with the same blank lines as in Rich text.
    pub(super) fn prefix_rows(&mut self, format: MarkdownFormat, cx: &mut Context<Self>) {
        let Some(kind) = format.block_format() else {
            return;
        };
        let rows = touched_rows(self.text(), &self.selected_range).collect::<Vec<_>>();
        let edits = rows
            .iter()
            .enumerate()
            .filter_map(|(index, &row)| Some((row..row, format.block_prefix(index + 1)?)))
            .collect::<Vec<_>>();
        self.edit_block_markers(&edits, &rows, BlockChange::Applied(kind), cx);
    }

    /// Applies all marker changes on `rows` (their starts, in order) as one undo step, with the
    /// blank lines that keep them apart from their neighbours, retaining the caret and
    /// selection direction.
    fn edit_block_markers(
        &mut self,
        edits: &[(Range<usize>, String)],
        rows: &[usize],
        change: BlockChange,
        cx: &mut Context<Self>,
    ) {
        let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else {
            return;
        };
        let text = self.text();
        let Some(edit) = BlockEdit::plan(
            text,
            edits,
            first..line_end(text, last),
            change,
            &self.selected_range,
        ) else {
            return;
        };
        let reversed = self.selection_reversed;
        self.replace(edit.range, &edit.replacement, cx);
        self.selected_range = edit.selection;
        self.selection_reversed = reversed;
        self.finish_edit_selection();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    /// Each block button toggles the same selection back to its original source, including Unicode.
    #[gpui::test]
    fn rich_block_formats_toggle_and_preserve_selection(cx: &mut TestAppContext) {
        let editor = cx.new(|cx| TextArea::comment("", cx));
        editor.update(cx, |area, cx| {
            area.set_github_markdown(true, cx);
            for format in [
                MarkdownFormat::Heading,
                MarkdownFormat::Quote,
                MarkdownFormat::Bullets,
                MarkdownFormat::Numbered,
                MarkdownFormat::Checklist,
                MarkdownFormat::CodeBlock,
            ] {
                let source = "naïve α\nβeta";
                area.set_text(source, cx);
                area.selected_range = 0..source.len();
                format.apply(area, cx);
                assert!(
                    area.rich_format_active(format),
                    "{}: {:?}",
                    format.label(),
                    area.text()
                );
                format.apply(area, cx);
                assert_eq!(area.text(), source, "{}", format.label());
                assert_eq!(area.selected_range, 0..source.len());
                assert!(!area.rich_format_active(format));

                area.set_text("", cx);
                format.apply(area, cx);
                assert!(
                    area.rich_format_active(format),
                    "{} at a caret: {:?}",
                    format.label(),
                    area.text()
                );
                format.apply(area, cx);
                assert_eq!(area.text(), "");
                assert_eq!(area.selected_range, 0..0);
            }
        });
    }

    /// A mixed list normalizes every selected row without duplicating markers or damaging a
    /// checked item. The line after the list is not glued under its last item (where it would
    /// be a lazy continuation of that item): a blank line keeps it apart, and toggling the list
    /// off again leaves that blank line.
    #[gpui::test]
    fn changes_between_list_formats_preserve_other_lines(cx: &mut TestAppContext) {
        let editor = cx.new(|cx| TextArea::comment("", cx));
        editor.update(cx, |area, cx| {
            area.set_github_markdown(true, cx);
            area.set_text("- [X] checked\n* other\nnext", cx);
            area.selected_range = 6..area.text().find("next").unwrap();
            area.selection_reversed = true;
            MarkdownFormat::Checklist.apply(area, cx);
            assert_eq!(area.text(), "- [X] checked\n- [ ] other\n\nnext");
            assert!(area.selection_reversed);
            MarkdownFormat::Numbered.apply(area, cx);
            assert_eq!(area.text(), "1. checked\n2. other\n\nnext");
            MarkdownFormat::Numbered.apply(area, cx);
            assert_eq!(area.text(), "checked\nother\n\nnext");
            assert_eq!(
                &area.text()[area.selected_range.clone()],
                "checked\nother\n"
            );
        });
    }

    /// Existing fences retain literal source and the replacement range of a GitHub suggestion.
    #[gpui::test]
    fn block_controls_preserve_literal_code(cx: &mut TestAppContext) {
        let editor = cx.new(|cx| TextArea::comment("", cx));
        editor.update(cx, |area, cx| {
            area.set_github_markdown(true, cx);
            let raw = "before\n\n~~~rust\n- not a list\n~~~\n\nafter";
            area.set_text(raw, cx);
            let position = raw.find("list").unwrap();
            area.selected_range = position..position;
            assert!(!area.rich_format_active(MarkdownFormat::Bullets));
            MarkdownFormat::Bullets.apply(area, cx);
            assert_eq!(area.text(), raw);
            MarkdownFormat::CodeBlock.apply(area, cx);
            assert_eq!(area.text(), "before\n\n- not a list\n\nafter");
            let position = area.text().find("list").unwrap();
            assert_eq!(area.selected_range, position..position);

            area.set_text("", cx);
            area.insert_suggestion("λ", cx);
            let body = area.text().to_owned();
            MarkdownFormat::CodeBlock.apply(area, cx);
            assert_eq!(area.text(), body);
        });
    }
}
