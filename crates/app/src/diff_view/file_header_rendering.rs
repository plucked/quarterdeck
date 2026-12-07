use std::rc::Rc;

use gpui::{App, ClickEvent, Div, Stateful, Window, div, prelude::*};
use qd_github::PullRequestFile;

use super::FileDiffState;
use super::file_card_rendering::file_card_border;
use super::file_header_path::FileHeaderPath;
use super::file_status_badge::render_file_status_badge;
use super::tree_locate_button::TreeLocateButton;
use crate::controls::{
    CheckState, Checkbox, FilePathLabel, FoldChevron, FoldState, NumberFlow, Pill, PillStyle,
    TextTooltip,
};
use crate::theme;

/// The pill a file's header shows when the file changed since the user
/// marked it viewed (its mark was for another patch), and its tooltip.
const CHANGED_PILL: &str = "Changed";
const CHANGED_SINCE_VIEWED_HINT: &str = "Changed since you marked it viewed";

/// A click handler shared by several elements of one file.
pub type FileClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The file's header row, the top of its card: chevron, status, path
/// (old → new for renames) with the button showing the file in the file
/// tree right after it, line counts, a "Changed" pill when the file changed
/// since the user marked it viewed, and the viewed checkbox. When the row
/// narrows, the directory gives way first, then the pill (whole or not at
/// all, `FileHeaderPath`), then the file name; counts and the checkbox keep
/// their width. The parts are spaced by margins, not the row's gap, so a
/// hidden pill leaves no space behind. Clicking the row collapses or expands
/// the file; clicking the button or the checkbox does only what it says.
pub fn render_file_header(
    index: usize,
    file: &PullRequestFile,
    state: FileDiffState,
    is_current: bool,
    on_toggle_collapsed: FileClickHandler,
    on_toggle_viewed: FileClickHandler,
    on_show_in_tree: FileClickHandler,
) -> Stateful<Div> {
    div()
        .id(("file-header", index))
        .when(is_current, |header| {
            header.debug_selector(move || format!("active-file-header-{index}"))
        })
        .flex()
        .items_center()
        .px_3()
        .py_1p5()
        .bg(if is_current {
            theme::active_file_header_bg()
        } else {
            theme::surface()
        })
        .border_1()
        .rounded_t_md()
        .border_color(file_card_border(is_current))
        .text_sm()
        .cursor_pointer()
        .on_click(move |event, window, cx| on_toggle_collapsed(event, window, cx))
        .child(FoldChevron::new(
            ("file-fold", index),
            FoldState::of(state.is_collapsed),
        ))
        .child(render_file_status_badge(&file.status).ml_2().mr_2())
        // The path, keeping the file name when too long, with the tree button right after it.
        // The path, keeping the file name when too long, with the tree button
        // right after it, then the "Changed" pill when it fits whole.
        .child({
            let path = FileHeaderPath::new(
                index,
                render_file_path(index, file),
                TreeLocateButton::new(("show-in-tree", index), move |event, window, cx| {
                    on_show_in_tree(event, window, cx);
                }),
            );
            if state.is_changed_since_viewed {
                path.pill(render_changed_pill(index))
            } else {
                path
            }
        })
        .child(
            div()
                .flex_none()
                .ml_2()
                .flex()
                .gap_1p5()
                .text_xs()
                .child(
                    div()
                        .text_color(theme::added())
                        .child(NumberFlow::label(format!("+{}", file.additions))),
                )
                .child(
                    div()
                        .text_color(theme::removed())
                        .child(NumberFlow::label(format!("−{}", file.deletions))),
                ),
        )
        .child(
            div()
                .id(("viewed", index))
                .debug_selector(move || format!("viewed-{index}"))
                .flex_none()
                .flex()
                .items_center()
                .gap_1p5()
                .ml_3()
                .px_1p5()
                .py_0p5()
                .rounded_md()
                .text_xs()
                .text_color(if state.is_viewed {
                    theme::text()
                } else {
                    theme::muted()
                })
                .hover(|style| style.bg(theme::hover()))
                // The checkbox click must not also collapse the file.
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    on_toggle_viewed(event, window, cx);
                })
                .child(Checkbox::new(CheckState::from_bool(state.is_viewed)))
                .child("Viewed"),
        )
}

/// The "Changed" pill with its tooltip, its spacing inside it so both show
/// or hide together (`FileHeaderPath` shows it whole or not at all).
fn render_changed_pill(index: usize) -> Stateful<Div> {
    div()
        .id(("changed-since-viewed", index))
        .debug_selector(move || format!("changed-since-viewed-{index}"))
        .flex_none()
        .flex()
        .pl_2()
        .tooltip(TextTooltip::builder(CHANGED_SINCE_VIEWED_HINT))
        .child(Pill::new(CHANGED_PILL, PillStyle::Tinted(theme::accent())).compact())
}

/// The file's path on one line: the old path for a rename, the directory
/// muted and the name in full color. A narrow row shortens the old path, then
/// the directory, from their start, and keeps the name.
fn render_file_path(index: usize, file: &PullRequestFile) -> FilePathLabel {
    let label = FilePathLabel::new(("file-path", index), file.filename.clone());
    match file
        .previous_filename
        .as_ref()
        .filter(|previous| **previous != file.filename)
    {
        Some(previous) => label.renamed_from(previous.clone()),
        None => label,
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Bounds, Context, IntoElement, Pixels, Render, TestAppContext, VisualTestContext, Window,
        div, px, size,
    };

    use super::*;

    /// A path whose directory alone is wider than a narrow header.
    const LONG_PATH: &str =
        "src/gadgets/widgets/sprockets/very/deeply/nested/folders/gadget_settings.rs";

    /// Draws one file header across the whole window, in the given state.
    struct HeaderTestView(PullRequestFile, FileDiffState);

    impl Render for HeaderTestView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let ignore_click: FileClickHandler = Rc::new(|_, _, _| {});
            div().size_full().flex().flex_col().child(
                render_file_header(
                    0,
                    &self.0,
                    self.1,
                    false,
                    ignore_click.clone(),
                    ignore_click.clone(),
                    ignore_click,
                )
                .debug_selector(|| "file-header-row".into()),
            )
        }
    }

    /// A modified file at `path`.
    fn file_at(path: &str) -> PullRequestFile {
        PullRequestFile {
            filename: path.into(),
            previous_filename: None,
            status: "modified".into(),
            additions: 32,
            deletions: 4,
            patch: None,
            sha: None,
        }
    }

    /// A file moved from `previous` to `path`.
    fn renamed_file(previous: &str, path: &str) -> PullRequestFile {
        PullRequestFile {
            previous_filename: Some(previous.into()),
            status: "renamed".into(),
            ..file_at(path)
        }
    }

    /// The header's parts after laying it out at `width`.
    fn lay_out_at(visual: &mut VisualTestContext, width: f32) -> HeaderParts {
        visual.simulate_resize(size(px(width), px(200.)));
        visual.run_until_parked();
        let mut bounds_of = |selector: &'static str| visual.debug_bounds(selector).unwrap();
        HeaderParts {
            row: bounds_of("file-header-row"),
            lead: bounds_of("file-path-0-lead"),
            name: bounds_of("file-path-0-name"),
            locate: bounds_of("show-in-tree-0"),
            viewed: bounds_of("viewed-0"),
        }
    }

    /// Where a header's parts were laid out.
    struct HeaderParts {
        row: Bounds<Pixels>,
        lead: Bounds<Pixels>,
        name: Bounds<Pixels>,
        locate: Bounds<Pixels>,
        viewed: Bounds<Pixels>,
    }

    /// Whether `inner` lies horizontally within `outer`.
    fn is_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
        inner.left() >= outer.left() && inner.right() <= outer.right()
    }

    /// A narrow header shortens the directory and keeps the whole file name,
    /// the tree button and the Viewed box inside the row.
    #[gpui::test]
    fn narrow_header_keeps_the_file_name(cx: &mut TestAppContext) {
        let (_, visual) =
            cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), FileDiffState::default()));

        // Natural widths, where everything fits.
        let wide = lay_out_at(visual, 2000.);
        assert!(wide.name.size.width > Pixels::ZERO);

        // Narrow: the directory gives way, the name does not.
        let narrow = lay_out_at(visual, 420.);
        assert!(narrow.lead.size.width < wide.lead.size.width);
        assert_eq!(narrow.name.size.width, wide.name.size.width);
        assert!(is_inside(narrow.name, narrow.row));
        assert!(narrow.name.right() <= narrow.locate.left());
        assert!(is_inside(narrow.locate, narrow.row));
        assert!(is_inside(narrow.viewed, narrow.row));
    }

    /// At a comfortable width the whole path shows, nothing shortened.
    #[gpui::test]
    fn comfortable_header_shortens_nothing(cx: &mut TestAppContext) {
        let (_, visual) =
            cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), FileDiffState::default()));
        let wide = lay_out_at(visual, 2000.);
        assert!(wide.name.size.width > Pixels::ZERO);
        let comfortable = lay_out_at(visual, 1000.);
        assert_eq!(comfortable.lead.size.width, wide.lead.size.width);
        assert_eq!(comfortable.name.size.width, wide.name.size.width);
        assert!(comfortable.locate.left() >= comfortable.name.right());
        assert!(is_inside(comfortable.viewed, comfortable.row));
    }

    /// A name wider than the row is cut at its end and pushes nothing out.
    #[gpui::test]
    fn name_wider_than_the_row_is_cut_inside_it(cx: &mut TestAppContext) {
        let path = format!("src/{}.rs", "a_very_long_file_name".repeat(6));
        let (_, visual) =
            cx.add_window_view(|_, _| HeaderTestView(file_at(&path), FileDiffState::default()));
        let narrow = lay_out_at(visual, 360.);
        assert_eq!(narrow.lead.size.width, Pixels::ZERO);
        assert!(narrow.name.size.width > Pixels::ZERO);
        assert!(is_inside(narrow.name, narrow.row));
        assert!(narrow.name.right() <= narrow.locate.left());
        assert!(is_inside(narrow.locate, narrow.row));
        assert!(is_inside(narrow.viewed, narrow.row));
    }

    /// A narrow header of a moved file keeps the name; the old directory and
    /// the directory give way.
    #[gpui::test]
    fn narrow_rename_header_keeps_the_file_name(cx: &mut TestAppContext) {
        let file = renamed_file(
            "src/sprockets/old/deeply/nested/place/gadget_settings.rs",
            LONG_PATH,
        );
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file, FileDiffState::default()));
        let wide = lay_out_at(visual, 2000.);
        assert!(wide.name.size.width > Pixels::ZERO);
        let narrow = lay_out_at(visual, 420.);
        assert!(narrow.lead.size.width < wide.lead.size.width);
        assert_eq!(narrow.name.size.width, wide.name.size.width);
        assert!(is_inside(narrow.name, narrow.row));
        assert!(narrow.name.right() <= narrow.locate.left());
        assert!(is_inside(narrow.locate, narrow.row));
        assert!(is_inside(narrow.viewed, narrow.row));
    }

    /// A file at the repository root has nothing before its name.
    #[gpui::test]
    fn root_file_header_shows_only_the_name(cx: &mut TestAppContext) {
        let (_, visual) = cx
            .add_window_view(|_, _| HeaderTestView(file_at("Makefile"), FileDiffState::default()));
        let header = lay_out_at(visual, 420.);
        assert_eq!(header.lead.size.width, Pixels::ZERO);
        assert!(header.name.size.width > Pixels::ZERO);
        assert_eq!(header.name.left(), header.lead.right());
        assert!(header.name.right() <= header.locate.left());
        assert!(is_inside(header.viewed, header.row));
    }

    /// How much of `pill` shows inside the clipped `path` area: its whole
    /// width while it sits on the area's line, nothing once it wrapped below.
    fn shown_width(pill: Bounds<Pixels>, path: Bounds<Pixels>) -> Pixels {
        if pill.top() < path.bottom() {
            pill.size.width
        } else {
            Pixels::ZERO
        }
    }

    /// A file changed since viewed shows its pill whole or not at all, from
    /// 1000 down to 300 px in 20 px steps: once the row cannot hold the whole
    /// pill beside the whole name it is hidden for good; wherever it shows,
    /// the name keeps its comfortable width and the pill sits after the tree
    /// button, before the counts and the Viewed box, which stays in the row.
    #[gpui::test]
    fn changed_pill_shows_whole_or_not_at_all(cx: &mut TestAppContext) {
        let state = FileDiffState {
            is_changed_since_viewed: true,
            ..FileDiffState::default()
        };
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), state));

        // Comfortable: the whole pill and the whole name.
        let wide = lay_out_at(visual, 2000.);
        let pill_width = visual
            .debug_bounds("changed-since-viewed-0")
            .unwrap()
            .size
            .width;
        assert!(pill_width > Pixels::ZERO);

        // Narrowing: whole while it shows, then gone for good.
        let mut was_hidden = false;
        let mut width = 1000.;
        while width >= 300. {
            let parts = lay_out_at(visual, width);
            let pill = visual.debug_bounds("changed-since-viewed-0").unwrap();
            let path = visual.debug_bounds("file-header-path-0").unwrap();
            let shown = shown_width(pill, path);
            assert!(
                shown == pill_width || shown == Pixels::ZERO,
                "at {width}: {shown:?}"
            );
            if shown == pill_width {
                assert!(!was_hidden, "at {width}: shown again after hiding");
                assert_eq!(parts.name.size.width, wide.name.size.width, "at {width}");
                assert!(parts.locate.right() <= pill.left(), "at {width}");
                assert!(pill.right() <= path.right(), "at {width}");
                assert!(pill.right() <= parts.viewed.left(), "at {width}");
            } else {
                was_hidden = true;
            }
            assert!(is_inside(parts.viewed, parts.row), "at {width}");
            width -= 20.;
        }
        let comfortable = lay_out_at(visual, 1000.);
        let comfortable_pill = visual.debug_bounds("changed-since-viewed-0").unwrap();
        let comfortable_path = visual.debug_bounds("file-header-path-0").unwrap();
        assert_eq!(shown_width(comfortable_pill, comfortable_path), pill_width);
        assert_eq!(comfortable.name.size.width, wide.name.size.width);
        assert!(was_hidden, "the pill never gave way");
    }

    /// With the pill gone, the header lays out exactly as without one.
    #[gpui::test]
    fn a_vanished_pill_leaves_no_space(cx: &mut TestAppContext) {
        let changed = FileDiffState {
            is_changed_since_viewed: true,
            ..FileDiffState::default()
        };
        let (_, with_pill) = cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), changed));
        let flagged = lay_out_at(with_pill, 320.);
        let (_, without_pill) =
            cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), FileDiffState::default()));
        let plain = lay_out_at(without_pill, 320.);
        assert_eq!(flagged.viewed, plain.viewed);
        assert_eq!(flagged.name, plain.name);
        assert_eq!(flagged.locate, plain.locate);
    }

    /// A file not changed since viewed shows no pill.
    #[gpui::test]
    fn unchanged_file_shows_no_pill(cx: &mut TestAppContext) {
        let (_, visual) =
            cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH), FileDiffState::default()));
        lay_out_at(visual, 1000.);
        assert!(visual.debug_bounds("changed-since-viewed-0").is_none());
    }
}
