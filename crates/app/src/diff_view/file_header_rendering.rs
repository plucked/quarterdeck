use std::rc::Rc;

use gpui::{App, ClickEvent, Div, Stateful, Window, div, prelude::*};
use qd_github::PullRequestFile;

use super::FileDiffState;
use super::file_status_badge::render_file_status_badge;
use super::tree_locate_button::TreeLocateButton;
use crate::controls::{CheckState, Checkbox, FilePathLabel, FoldChevron, FoldState, NumberFlow};
use crate::theme;

/// A click handler shared by several elements of one file.
pub type FileClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The file's header row, the top of its card: chevron, status, path
/// (old → new for renames) with the button showing the file in the file
/// tree right after it, line counts and the viewed checkbox. Clicking the
/// row collapses or expands the file; clicking the button or the checkbox
/// does only what it says.
pub fn render_file_header(
    index: usize,
    file: &PullRequestFile,
    state: FileDiffState,
    on_toggle_collapsed: FileClickHandler,
    on_toggle_viewed: FileClickHandler,
    on_show_in_tree: FileClickHandler,
) -> Stateful<Div> {
    div()
        .id(("file-header", index))
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1p5()
        .bg(theme::surface())
        .border_1()
        .rounded_t_md()
        .border_color(theme::border())
        .text_sm()
        .cursor_pointer()
        .on_click(move |event, window, cx| on_toggle_collapsed(event, window, cx))
        .child(FoldChevron::new(
            ("file-fold", index),
            FoldState::of(state.is_collapsed),
        ))
        .child(render_file_status_badge(&file.status))
        // The path, keeping the file name when too long, with the tree button right after it.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_1()
                .child(render_file_path(index, file))
                .child(TreeLocateButton::new(
                    ("show-in-tree", index),
                    move |event, window, cx| on_show_in_tree(event, window, cx),
                )),
        )
        .child(
            div()
                .flex_none()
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
                .ml_1()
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

    /// Draws one file header across the whole window.
    struct HeaderTestView(PullRequestFile);

    impl Render for HeaderTestView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let ignore_click: FileClickHandler = Rc::new(|_, _, _| {});
            div().size_full().flex().flex_col().child(
                render_file_header(
                    0,
                    &self.0,
                    FileDiffState::default(),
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
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH)));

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
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file_at(LONG_PATH)));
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
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file_at(&path)));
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
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file));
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
        let (_, visual) = cx.add_window_view(|_, _| HeaderTestView(file_at("Makefile")));
        let header = lay_out_at(visual, 420.);
        assert_eq!(header.lead.size.width, Pixels::ZERO);
        assert!(header.name.size.width > Pixels::ZERO);
        assert_eq!(header.name.left(), header.lead.right());
        assert!(header.name.right() <= header.locate.left());
        assert!(is_inside(header.viewed, header.row));
    }
}
