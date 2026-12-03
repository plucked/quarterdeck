use gpui::{Context, Entity, TestAppContext, VisualTestContext};
use qd_markdown::{MarkdownBlock, MarkdownDocument, SingleNewline};

use super::super::{TextArea, bind_text_area_keys};

/// A focused native input with the same text and action bindings as a review comment.
fn composer(cx: &mut TestAppContext) -> (Entity<TextArea>, &mut VisualTestContext) {
    cx.update(bind_text_area_keys);
    cx.add_window_view(|window, cx: &mut Context<TextArea>| {
        let mut area = TextArea::comment("", cx);
        area.set_github_markdown(true, cx);
        area.focus(window);
        area
    })
}

/// Puts `marked` (`|` marks the caret, two `|` a selection) into the composer.
fn set_marked(editor: &Entity<TextArea>, visual: &mut VisualTestContext, marked: &str) {
    let start = marked.find('|').unwrap();
    let end = marked.rfind('|').unwrap();
    let selection = match start.cmp(&end) {
        std::cmp::Ordering::Equal => start..start,
        std::cmp::Ordering::Less | std::cmp::Ordering::Greater => start..end - 1,
    };
    editor.update(visual, |area, cx| {
        area.set_text(marked.replace('|', ""), cx);
        area.selected_range = selection;
    });
}

/// The reported draft: a quote, Return twice and an answer. The answer is its own paragraph
/// in the source, in Rich text and in the rendered Preview.
#[gpui::test]
fn reply_under_a_quote_stays_outside_it(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    // Type the quote, leave it with a second Return, then answer.
    visual.simulate_input("> nearest her");
    visual.simulate_keystrokes("enter");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> nearest her\n> ");
        assert_eq!(area.editing_text(), "│ nearest her\n│ ");
    });
    visual.simulate_keystrokes("enter");
    visual.simulate_input("Nearest the Seedling?");
    editor.update(visual, |area, _| {
        let text = "> nearest her\n\nNearest the Seedling?";
        assert_eq!(area.text(), text);
        assert_eq!(area.editing_text(), "│ nearest her\n\nNearest the Seedling?");
        // The Preview renders the source: a quote of one paragraph, then a separate paragraph.
        let document = MarkdownDocument::parse(text, SingleNewline::LineBreak);
        let [MarkdownBlock::BlockQuote(quoted), MarkdownBlock::Paragraph(answer)] =
            document.blocks()
        else {
            panic!("{:?}", document.blocks());
        };
        assert!(matches!(quoted.as_slice(), [MarkdownBlock::Paragraph(line)] if line.text() == "nearest her"));
        assert_eq!(answer.text(), "Nearest the Seedling?");
    });
}

/// Return continues a quote with all its levels, also mid-row, and an empty row leaves one
/// level at a time; undo and redo replay each step with its caret.
#[gpui::test]
fn return_continues_and_leaves_quotes(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    // Mid-row: the rest of the row moves to the new quoted line.
    set_marked(&editor, visual, "> ab|cd");
    visual.simulate_keystrokes("enter");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> ab\n> cd");
        assert_eq!(area.selected_range, 7..7);
        assert_eq!(area.editing_text(), "│ ab\n│ cd");
    });
    visual.simulate_keystrokes("cmd-z");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> abcd");
        assert_eq!(area.selected_range, 4..4);
    });
    visual.simulate_keystrokes("cmd-shift-z");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> ab\n> cd"));

    // Nested: continue both levels, then leave them one at a time.
    set_marked(&editor, visual, "> > a|");
    for expected in ["> > a\n> > ", "> > a\n> \n> ", "> > a\n> \n"] {
        visual.simulate_keystrokes("enter");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), expected);
            assert_eq!(area.cursor_offset(), expected.len());
        });
    }
    visual.simulate_input("x");
    editor.update(visual, |area, _| {
        assert_eq!(area.editing_text(), "│ │ a\n│ \nx");
    });
    visual.simulate_keystrokes("cmd-z cmd-z");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> > a\n> \n> ");
        assert_eq!(area.cursor_offset(), area.text().len());
    });
    visual.simulate_keystrokes("cmd-shift-z");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> > a\n> \n"));
}

/// Inside a quote, list rules come first: Return continues and leaves the item, and the
/// empty quoted row left behind then leaves the quote.
#[gpui::test]
fn lists_inside_quotes_keep_their_rules(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    set_marked(&editor, visual, "> - a|");
    for expected in ["> - a\n> - ", "> - a\n> \n> ", "> - a\n> \n"] {
        visual.simulate_keystrokes("enter");
        editor.update(visual, |area, _| assert_eq!(area.text(), expected));
    }
}

/// Return inside a quoted code block keeps the code block's own rule: a new code line
/// carrying the quote marker.
#[gpui::test]
fn return_in_quoted_code_is_unchanged(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    set_marked(&editor, visual, "> ```\n> co|de\n> ```");
    visual.simulate_keystrokes("enter");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> ```\n> co\n> de\n> ```");
    });
}

/// Shift-Return on a quoted row continues the quote, even from an empty row; inside a list
/// item, quoted or not, it stays a plain line break in the item.
#[gpui::test]
fn shift_return_in_quotes(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    set_marked(&editor, visual, "> a|");
    visual.simulate_keystrokes("shift-enter");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> a\n> "));
    visual.simulate_keystrokes("shift-enter");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> a\n> \n> "));
    visual.simulate_keystrokes("cmd-z");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> a\n> ");
        assert_eq!(area.cursor_offset(), area.text().len());
    });
    visual.simulate_keystrokes("cmd-shift-z");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> a\n> \n> "));

    set_marked(&editor, visual, "> - a|");
    visual.simulate_keystrokes("shift-enter");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> - a\n"));
}

/// A quoted row holding only its markers below a list item's row is not part of the item:
/// Shift-Return there continues the quote, as Return does, instead of a plain newline that
/// would leave the quote.
#[gpui::test]
fn shift_return_on_an_empty_quoted_row_under_an_item(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    // Leave the item with Return twice, then Shift-Return.
    set_marked(&editor, visual, "> - a|");
    visual.simulate_keystrokes("enter enter shift-enter");
    editor.update(visual, |area, _| {
        assert_eq!(area.text(), "> - a\n> \n> \n> ");
        assert_eq!(area.cursor_offset(), area.text().len());
    });

    // The empty quoted row right below the item.
    set_marked(&editor, visual, "> - a\n> |");
    visual.simulate_keystrokes("shift-enter");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> - a\n> \n> "));
}

/// Return right after the closing fence of a code block in a quote or list item follows that
/// container's rule: the quote goes on, the list gets its next item; typing lands inside.
/// Return within the code is unchanged.
#[gpui::test]
fn return_after_a_closing_fence_stays_in_the_container(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (marked, key, expected) in [
        ("> ```\n> x\n> ```|", "enter", "> ```\n> x\n> ```\n> x"),
        (
            "> ```\n> x\n> ```|",
            "shift-enter",
            "> ```\n> x\n> ```\n> x",
        ),
        (
            "> > ```\n> > x\n> > ```|",
            "enter",
            "> > ```\n> > x\n> > ```\n> > x",
        ),
        ("- ```\n  x\n  ```|", "enter", "- ```\n  x\n  ```\n- x"),
        (
            "> - ```\n>   x\n>   ```|",
            "enter",
            "> - ```\n>   x\n>   ```\n> - x",
        ),
        // Inside the code, or before its closing fence: the code block's own rule.
        ("> ```\n> x|\n> ```", "enter", "> ```\n> x\n> x\n> ```"),
        // An unfinished code block runs to the end: the caret there is in the code.
        ("> ```\n> x|", "enter", "> ```\n> x\n> x"),
    ] {
        set_marked(&editor, visual, marked);
        visual.simulate_keystrokes(key);
        visual.simulate_input("x");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), expected, "{marked:?} {key}");
        });
    }
}

/// Return over a selection spanning rows acts as if the selection were deleted first: the
/// text after it starts the next quoted line or list item instead of trailing lazily.
#[gpui::test]
fn return_over_rows_continues_the_first_row(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    for (marked, expected) in [
        ("> a|b\n> c|d", "> a\n> d"),
        ("> a|b\nc|d", "> a\n> d"),
        ("- a|b\n- c|d", "- a\n- d"),
        ("- a|b\n\nc|d", "- a\n- d"),
        ("a|b\n> c|d", "a\nd"),
    ] {
        set_marked(&editor, visual, marked);
        visual.simulate_keystrokes("enter");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), expected, "{marked:?}");
        });
        visual.simulate_keystrokes("cmd-z");
        editor.update(visual, |area, _| {
            assert_eq!(area.text(), marked.replace('|', ""), "{marked:?}");
        });
    }
}
