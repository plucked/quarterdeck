use gpui::{Context, Entity, TestAppContext, VisualTestContext, point, px};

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

/// Sets `text` with the caret at `caret` (a source offset) and lets the window paint it.
fn show(editor: &Entity<TextArea>, visual: &mut VisualTestContext, text: &str, caret: usize) {
    editor.update(visual, |area, cx| {
        area.set_text(text, cx);
        area.selected_range = caret..caret;
        cx.notify();
    });
    visual.run_until_parked();
}

/// A lazy line written elsewhere (`> quote\nreply`) is inside the quote: Rich text draws the
/// quote's bar before it and indents it like the quoted text, without changing the text.
#[gpui::test]
fn lazy_line_shows_inside_its_quote(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    show(&editor, visual, "> quote\nreply", 0);
    editor.update(visual, |area, _| {
        assert_eq!(area.editing_text(), "│ quote\nreply");
        let layout = area.last_layout.as_ref().expect("painted");
        // The second line carries a lead, as wide as the quoted line's `│ `.
        assert_eq!(layout.leads.len(), 1);
        let (line, lead) = &layout.leads[0];
        assert_eq!(*line, 1);
        assert_eq!(lead.text.as_ref(), "│ ");
        let quoted_text = layout.position_for_offset("│ ".len());
        let reply = layout.position_for_offset("│ quote\n".len());
        assert_eq!(layout.indents, [px(0.), lead.width]);
        assert_eq!(reply.x, quoted_text.x);
        // A click in the lead puts the caret at the line's start.
        assert_eq!(
            layout.offset_for_position(point(px(1.), reply.y + px(1.))),
            "│ quote\n".len()
        );
    });
}

/// A lazy line in a list item is indented like the item's text, with no marker shown.
#[gpui::test]
fn lazy_line_in_a_list_item_is_indented(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    show(&editor, visual, "- item\nmore", 0);
    editor.update(visual, |area, _| {
        let layout = area.last_layout.as_ref().expect("painted");
        let (_, lead) = &layout.leads[0];
        assert_eq!(lead.text.as_ref(), "• ");
        let item_text = layout.position_for_offset("• ".len());
        assert_eq!(layout.position_for_offset("• item\n".len()).x, item_text.x);
    });
}

/// A selection ending at the start of a lazy line highlights from the line's indent, leaving
/// its lead (the quote bar's room) unselected.
#[gpui::test]
fn selection_ending_on_a_lazy_line_skips_its_lead(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    show(&editor, visual, "> quote\nreply", 0);
    editor.update(visual, |area, _| {
        let layout = area.last_layout.as_ref().expect("painted");
        let reply = "│ quote\n".len();
        let rects = layout.selection_rects(&("│ ".len()..reply), px(400.));
        let last = rects.last().expect("a rectangle per row");
        assert_eq!(last.origin.x, layout.indents[1]);
        assert!(layout.indents[1] > px(0.));
    });
}

/// Caret movement, selection, typing and deleting around a lazy line reach the same source
/// bytes as before the decoration.
#[gpui::test]
fn editing_across_a_lazy_line_maps_to_its_source(cx: &mut TestAppContext) {
    let (editor, visual) = composer(cx);
    let source = "> quote\nreply";

    // Right from the end of the quote lands at the reply's start; typing goes there.
    show(&editor, visual, source, "> quote".len());
    visual.simulate_keystrokes("right");
    visual.simulate_input("x");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> quote\nxreply"));

    // Up from the reply's start reaches the start of the quoted text, past the hidden marker.
    show(&editor, visual, source, "> quote\n".len());
    visual.simulate_keystrokes("up");
    visual.simulate_input("y");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> yquote\nreply"));

    // Down from inside the quote lands inside the reply at the same column.
    show(&editor, visual, source, "> qu".len());
    visual.simulate_keystrokes("down");
    visual.simulate_input("z");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> quote\nrezply"));

    // Backspace at the reply's start joins it to the quote.
    show(&editor, visual, source, "> quote\n".len());
    visual.simulate_keystrokes("backspace");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> quotereply"));

    // A selection from inside the quote into the reply, deleted.
    show(&editor, visual, source, "> quo".len());
    visual.simulate_keystrokes("shift-down backspace");
    editor.update(visual, |area, _| assert_eq!(area.text(), "> quoly"));
}
