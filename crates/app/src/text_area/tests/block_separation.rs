use gpui::{Context, Entity, TestAppContext, VisualTestContext};

use super::super::markdown_format::MarkdownFormat;
use super::super::{TextArea, bind_text_area_keys};

/// A focused review composer in Rich text.
fn composer(cx: &mut TestAppContext) -> (Entity<TextArea>, &mut VisualTestContext) {
    cx.update(bind_text_area_keys);
    cx.add_window_view(|window, cx: &mut Context<TextArea>| {
        let mut area = TextArea::comment("", cx);
        area.set_github_markdown(true, cx);
        area.focus(window);
        area
    })
}

/// Sets `marked` (`|` the caret) and presses `format`'s toolbar button; returns the text.
fn press(
    editor: &Entity<TextArea>,
    visual: &mut VisualTestContext,
    marked: &str,
    format: MarkdownFormat,
) -> String {
    editor.update(visual, |area, cx| {
        let caret = marked.find('|').unwrap();
        area.set_text(marked.replace('|', ""), cx);
        area.selected_range = caret..caret;
        format.apply(area, cx);
        area.text().to_owned()
    })
}

/// Applying a quote or list to rows above an ordinary line puts a blank line between them,
/// so the line is not pulled into the block; one undo takes back both.
#[gpui::test]
fn applied_blocks_keep_the_next_line_out(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (format, expected, shown) in [
        (MarkdownFormat::Quote, "> a\n\nb", "│ a\n\nb"),
        (MarkdownFormat::Bullets, "- a\n\nb", "• a\n\nb"),
        (MarkdownFormat::Numbered, "1. a\n\nb", "1. a\n\nb"),
        (MarkdownFormat::Checklist, "- [ ] a\n\nb", "• ☐ a\n\nb"),
    ] {
        assert_eq!(press(&editor, visual, "a|\nb", format), expected);
        editor.update(visual, |area, _| {
            assert_eq!(area.editing_text(), shown);
            let caret = expected.find('a').unwrap() + 1;
            assert_eq!(area.selected_range, caret..caret);
        });
        visual.simulate_keystrokes("cmd-z");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), "a\nb");
            assert_eq!(area.selected_range, 1..1);
        });
    }
}

/// Removing a block format from the end or middle of a block keeps the row out of the rows
/// that stay quoted or listed above it.
#[gpui::test]
fn removed_blocks_leave_the_row_apart(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (marked, format, expected) in [
        ("> a\n> b|", MarkdownFormat::Quote, "> a\n\nb"),
        ("> a\n> b|\n> c", MarkdownFormat::Quote, "> a\n\nb\n> c"),
        ("- a\n- b|", MarkdownFormat::Bullets, "- a\n\nb"),
        ("1. a\n2. b|", MarkdownFormat::Numbered, "1. a\n\nb"),
        (
            "- [ ] a\n- [ ] b|",
            MarkdownFormat::Checklist,
            "- [ ] a\n\nb",
        ),
        ("> a\n### b|", MarkdownFormat::Heading, "> a\n\nb"),
        ("> - a\n> - b|", MarkdownFormat::Bullets, "> - a\n>\n> b"),
        ("> a\n```\nb|\n```", MarkdownFormat::CodeBlock, "> a\n\nb"),
    ] {
        assert_eq!(
            press(&editor, visual, marked, format),
            expected,
            "{marked:?}"
        );
        editor.update(visual, |area, _| {
            let caret = expected.find('b').unwrap() + 1;
            assert_eq!(area.selected_range, caret..caret, "{marked:?}");
        });
        visual.simulate_keystrokes("cmd-z");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), marked.replace('|', ""));
        });
    }
}

/// Removing a format from a row that has a block above and an ordinary line below adds one
/// blank line, above the row: the row and the line under it stay one paragraph. Pressing again
/// puts the format back with the blank line the line below then needs; later presses switch
/// between those two texts without adding more.
#[gpui::test]
fn removing_mid_block_adds_one_blank_line(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (marked, format, [removed, reapplied, removed_again]) in [
        (
            "- a\n- |b\nc",
            MarkdownFormat::Bullets,
            ["- a\n\nb\nc", "- a\n\n- b\n\nc", "- a\n\nb\n\nc"],
        ),
        (
            "> a\n> |b\nc",
            MarkdownFormat::Quote,
            ["> a\n\nb\nc", "> a\n\n> b\n\nc", "> a\n\nb\n\nc"],
        ),
        (
            "> > a\n> |b\nc",
            MarkdownFormat::Quote,
            ["> > a\n\nb\nc", "> > a\n\n> b\n\nc", "> > a\n\nb\n\nc"],
        ),
    ] {
        // The first press removes the format and separates the row from the block above.
        assert_eq!(
            press(&editor, visual, marked, format),
            removed,
            "{marked:?}"
        );
        // Further presses alternate, with the caret kept on the row.
        let again = |visual: &mut VisualTestContext| {
            editor.update(visual, |area, cx| {
                format.apply(area, cx);
                area.text().to_owned()
            })
        };
        assert_eq!(again(visual), reapplied, "{marked:?}");
        assert_eq!(again(visual), removed_again, "{marked:?}");
        assert_eq!(again(visual), reapplied, "{marked:?}");
        editor.update(visual, |area, _| {
            assert_eq!(
                area.text()[area.cursor_offset()..].chars().next(),
                Some('b')
            );
        });
    }
}

/// List and heading buttons on a quoted row write their marker after the row's quote markers,
/// so the row stays in its quote; pressing again takes only that marker away. The quoted line
/// below a new item gets a blank quoted line before it, as an unquoted one would.
#[gpui::test]
fn block_markers_go_after_quote_markers(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (marked, format, applied, removed) in [
        (
            "> a\n> |b\n> c",
            MarkdownFormat::Numbered,
            "> a\n> 1. b\n>\n> c",
            "> a\n> b\n>\n> c",
        ),
        (
            "> a\n> |b\n> c",
            MarkdownFormat::Bullets,
            "> a\n> - b\n>\n> c",
            "> a\n> b\n>\n> c",
        ),
        (
            "> a\n> |b\n> c",
            MarkdownFormat::Checklist,
            "> a\n> - [ ] b\n>\n> c",
            "> a\n> b\n>\n> c",
        ),
        (
            "> > a\n> > |b",
            MarkdownFormat::Bullets,
            "> > a\n> > - b",
            "> > a\n> > b",
        ),
        (
            "> a\n> |b",
            MarkdownFormat::Heading,
            "> a\n> ### b",
            "> a\n> b",
        ),
        // Quote on a list row quotes the whole row, marker and all.
        ("- |b", MarkdownFormat::Quote, "> - b", "- b"),
    ] {
        assert_eq!(
            press(&editor, visual, marked, format),
            applied,
            "{marked:?}"
        );
        editor.update(visual, |area, cx| {
            assert!(area.rich_format_active(format), "{marked:?}");
            assert_eq!(
                area.text()[area.cursor_offset()..].chars().next(),
                Some('b')
            );
            format.apply(area, cx);
            assert_eq!(area.text(), removed, "{marked:?}");
        });
    }
}

/// An empty list item under a paragraph would read as a setext underline (`- `) or as text
/// (`1. `) until something is typed: it starts after a blank line. A checklist item is read
/// as an item already and needs none.
#[gpui::test]
fn empty_items_under_a_paragraph(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (format, expected) in [
        (MarkdownFormat::Bullets, "a\n\n- "),
        (MarkdownFormat::Numbered, "a\n\n1. "),
        (MarkdownFormat::Checklist, "a\n- [ ] "),
    ] {
        assert_eq!(press(&editor, visual, "a\n|", format), expected);
        editor.update(visual, |area, _| {
            assert_eq!(area.cursor_offset(), expected.len());
        });
        visual.simulate_input("x");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), format!("{expected}x"));
        });
    }
}

/// Plain Markdown editing (the Markdown tab, local notes) applies the same rule to the
/// prefixes it adds.
#[gpui::test]
fn source_mode_keeps_the_next_line_out(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    editor.update(visual, |area, cx| area.set_github_markdown(false, cx));
    assert_eq!(
        press(&editor, visual, "a|\nb", MarkdownFormat::Quote),
        "> a\n\nb"
    );
    assert_eq!(
        press(&editor, visual, "a\n|", MarkdownFormat::Bullets),
        "a\n\n- "
    );
}
