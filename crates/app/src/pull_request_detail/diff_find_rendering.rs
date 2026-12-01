use gpui::{Context, Div, div, prelude::*};

use super::detail_row::DetailRow;
use super::diff_find::DiffFind;
use super::diff_find_matches::DiffFindMatches;
use super::file_direction::FileDirection;
use super::pull_request_detail::PullRequestDetail;
use crate::app_commands::PreviousDiffMatch;
use crate::controls::{Button, TextTooltip};
use crate::diff_view::{CellMatches, DiffSide};
use crate::file_path_parts::FilePathParts;
use crate::theme;

impl PullRequestDetail {
    /// Paints the matches on row `row`'s lines, when they were found in
    /// the diff its file shows now. Split context shares one navigation
    /// stop across both cells.
    pub(super) fn diff_matches_for_row(&self, row: usize) -> [CellMatches; 2] {
        let mut cells = [CellMatches::default(), CellMatches::default()];
        let Some(find) = &self.diff_find else {
            return cells;
        };
        // The row's lines: one unified line, or a split row's old line and a different new one.
        let (file, hunk, lines) = match self.rows().get(row) {
            Some(DetailRow::UnifiedLine { file, hunk, line }) => (file, hunk, [Some(line), None]),
            Some(DetailRow::SplitLine {
                file,
                hunk,
                row: pair,
            }) => (
                file,
                hunk,
                [pair.old, pair.new.filter(|new| Some(*new) != pair.old)],
            ),
            _ => return cells,
        };
        let is_current_diff = self.loaded_files().get(file).is_some_and(|loaded| {
            find.matches
                .were_found_in(file, &loaded.diff, self.diff_settings.layout)
        });
        if !is_current_diff {
            return cells;
        }
        for line in lines.into_iter().flatten() {
            for (index, found) in find.matches.on_line(file, hunk, line) {
                let mut add = |column: usize| {
                    cells[column].ranges.push(found.range.clone());
                    if index == find.current {
                        cells[column].current = Some(found.range.clone());
                        cells[column].reveal = Some(find.reveal.clone());
                    }
                };
                add(usize::from(found.side == DiffSide::New));
                if found.mirrored {
                    add(1);
                }
            }
        }
        cells
    }

    /// The Find field, the selected match's file, the count over all
    /// files, navigation and dismissal.
    pub(super) fn render_diff_find(&self, cx: &Context<Self>) -> Option<Div> {
        let find = self.diff_find.as_ref()?;
        let path = find
            .current_match()
            .and_then(|found| self.loaded_files().get(found.file))
            .map(|loaded| loaded.filename().to_owned());
        let count = find.matches.len();
        let label = diff_find_count_label(FindProgress::of(find, cx), &find.matches, find.current);
        Some(
            div()
                .key_context("DiffFind")
                .on_action(cx.listener(|detail, _: &PreviousDiffMatch, window, cx| {
                    detail.move_diff_match(FileDirection::Previous, window, cx);
                }))
                .flex_none()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(theme::border())
                .bg(theme::panel())
                .child(
                    div()
                        .min_w(gpui::px(112.))
                        .flex_1()
                        .child(find.input.clone()),
                )
                .children(path.map(|path| {
                    div()
                        .id("diff-find-filename")
                        .max_w_1_4()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(theme::muted())
                        .child(FilePathParts::of(&path).name().to_owned())
                        .tooltip(TextTooltip::builder(path))
                }))
                .child(
                    div()
                        .flex_none()
                        .px_1()
                        .text_xs()
                        .text_color(theme::muted())
                        .child(label),
                )
                .child(
                    Button::new("previous-diff-match", "Previous")
                        .ghost()
                        .disabled(count == 0)
                        .on_click(cx.listener(|detail, _, window, cx| {
                            detail.move_diff_match(FileDirection::Previous, window, cx);
                        })),
                )
                .child(
                    Button::new("next-diff-match", "Next")
                        .ghost()
                        .disabled(count == 0)
                        .on_click(cx.listener(|detail, _, window, cx| {
                            detail.move_diff_match(FileDirection::Next, window, cx);
                        })),
                )
                .child(Button::new("close-diff-find", "Done").ghost().on_click(
                    cx.listener(|detail, _, window, cx| detail.close_diff_find(window, cx)),
                )),
        )
    }
}

/// Where the Find bar's search stands, for its count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FindProgress {
    /// The field is empty: nothing is searched.
    NoQuery,
    /// A search runs; matches kept from before may still show.
    Searching,
    /// The latest search has finished.
    Settled,
}

impl FindProgress {
    /// How far `find`'s search is.
    fn of(find: &DiffFind, cx: &Context<PullRequestDetail>) -> Self {
        if find.input.read(cx).text().is_empty() {
            return Self::NoQuery;
        }
        match find.search {
            Some(_) => Self::Searching,
            None => Self::Settled,
        }
    }
}

/// The count beside the field: nothing without a query, `Searching…` until
/// a first result, `No matches`, else `N of M` over all files, with a `+`
/// when the bound cut the matches short.
fn diff_find_count_label(
    progress: FindProgress,
    matches: &DiffFindMatches,
    current: usize,
) -> String {
    let more = if matches.is_partial() { "+" } else { "" };
    match (progress, matches.is_empty()) {
        (FindProgress::NoQuery, _) => String::new(),
        (FindProgress::Searching, true) => "Searching…".to_owned(),
        (FindProgress::Settled, true) => "No matches".to_owned(),
        (FindProgress::Searching | FindProgress::Settled, false) => {
            format!("{} of {}{more}", current + 1, matches.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use qd_cache::DiffLayout;
    use qd_diff::{DiffOptions, FileDiff};

    use super::*;
    use crate::pull_request_detail::diff_find_matches::MAX_DIFF_FIND_MATCHES;
    use crate::pull_request_detail::diff_find_scope::DiffFindScope;
    use crate::pull_request_detail::scoped_file::ScopedFile;

    /// The matches of `query` in one added line `text`.
    fn matches_in(text: &str, query: &str) -> DiffFindMatches {
        let diff = Arc::new(FileDiff::build(
            &format!("@@ -0,0 +1 @@\n+{text}\n"),
            DiffOptions::default(),
        ));
        let scope = DiffFindScope::new(DiffLayout::Unified, vec![ScopedFile { file: 0, diff }]);
        DiffFindMatches::search(scope, query, &AtomicBool::new(false)).unwrap()
    }

    /// The count says nothing without a query, waits for a first result,
    /// counts over all files and marks a partial count.
    #[test]
    fn labels_the_count() {
        let none = DiffFindMatches::default();
        assert_eq!(diff_find_count_label(FindProgress::NoQuery, &none, 0), "");
        assert_eq!(
            diff_find_count_label(FindProgress::Searching, &none, 0),
            "Searching…"
        );
        assert_eq!(
            diff_find_count_label(FindProgress::Settled, &none, 0),
            "No matches"
        );
        let three = matches_in("gadget gadget gadget", "gadget");
        assert_eq!(
            diff_find_count_label(FindProgress::Searching, &three, 1),
            "2 of 3"
        );
        let crowded = matches_in(&"a".repeat(MAX_DIFF_FIND_MATCHES + 1), "a");
        assert_eq!(
            diff_find_count_label(FindProgress::Settled, &crowded, 0),
            format!("1 of {MAX_DIFF_FIND_MATCHES}+")
        );
    }
}
