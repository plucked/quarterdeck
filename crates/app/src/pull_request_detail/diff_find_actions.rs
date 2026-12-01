use gpui::{AppContext as _, Context, ListOffset, Window, px};

use super::detail_mode::DetailMode;
use super::detail_row::DetailRow;
use super::diff_find::{DiffFind, DiffFindSearch};
use super::diff_find_end::DiffFindEnd;
use super::diff_find_matches::{DiffFindMatch, DiffFindMatches};
use super::diff_find_place::DiffFindPlace;
use super::diff_find_reveal::DiffFindReveal;
use super::diff_find_scope::DiffFindScope;
use super::diff_find_start::DiffFindStart;
use super::file_direction::FileDirection;
use super::place_in_file::PlaceInFile;
use super::pull_request_detail::PullRequestDetail;
use super::run_cancel::RunCancel;
use super::scoped_file::ScopedFile;
use crate::diff_view::{DiffMatchReveal, DiffSide};
use crate::text_area::{TextArea, TextAreaEvent, TextAreaSelectAll};

/// How the diff reaches the selected match, decided by
/// `PullRequestDetail::decide_match_reveal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchReveal {
    /// Its line has this row: scroll there.
    Row(usize),
    /// Its file is collapsed: expand it, as a click on its header does, then scroll.
    UnfoldFile,
    /// Its line has no row and expanding would not give it one: its file
    /// is not in the shown diff (hidden by a filter or Hide viewed), or the
    /// matches were found in another diff or layout. Wait for the next search.
    Unreachable,
}

/// What an explicit step (Return, Next, Previous) does, decided by
/// `PullRequestDetail::decide_find_step`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FindStep {
    /// The selected match sits in a collapsed file the reader was never
    /// shown: show that match (unfolding its file) instead of skipping it.
    ShowSelected,
    /// Move to the next or previous match and show it, unfolding its file.
    Advance,
}

impl PullRequestDetail {
    /// Opens Find over every file of the shown diff (Diff, or a guided
    /// step) and focuses the query; when open, selects the query.
    pub fn open_diff_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_drawer.preview.is_some()
            || !(self.brief().mode == DetailMode::Diff || self.guided_diff_active())
            || self.loaded_files().is_empty()
        {
            return;
        }
        if let Some(find) = &self.diff_find {
            find.input.read(cx).focus(window);
            window.dispatch_action(Box::new(TextAreaSelectAll), cx);
            return;
        }

        // Typing searches every shown file; rebuilt rows re-check what is shown before the next paint.
        let input = cx.new(|cx| TextArea::single_line("Find in diff…", cx));
        let on_input =
            cx.subscribe_in(&input, window, |detail, _, event, window, cx| match event {
                TextAreaEvent::Changed => detail.search_diff_for_query(cx),
                TextAreaEvent::LayoutChanged
                | TextAreaEvent::FormattingChanged
                | TextAreaEvent::SubmitNow => {}
                TextAreaEvent::Submit => detail.move_diff_match(FileDirection::Next, window, cx),
                TextAreaEvent::Cancel => detail.close_diff_find(window, cx),
            });
        let on_rows = cx.observe_self(|detail, cx| {
            if detail
                .diff_find
                .as_ref()
                .is_some_and(|find| find.rows_changed)
            {
                detail.rescope_diff_find(cx);
            }
        });

        // The code cell of the selected match reports how far its file must scroll sideways.
        let detail = cx.weak_entity();
        let reveal = DiffMatchReveal::new(move |offset, cx| {
            let detail = detail.clone();
            cx.defer(move |cx| {
                detail
                    .update(cx, |detail, cx| {
                        let file = detail
                            .diff_find
                            .as_ref()
                            .and_then(DiffFind::current_match)
                            .map(|found| found.file);
                        if let Some(file) = file {
                            detail.horizontal_offsets.insert(file, offset);
                            cx.notify();
                        }
                    })
                    .ok();
            });
        });
        input.read(cx).focus(window);
        self.diff_find = Some(DiffFind {
            input,
            matches: DiffFindMatches::default(),
            current: 0,
            reveal,
            search: None,
            searched: self.diff_find_scope(),
            rows_changed: false,
            _subscriptions: [on_input, on_rows],
        });
        cx.notify();
    }

    /// Notes that rows were rebuilt; once the rebuild is done, Find
    /// compares what the diff shows with what it searched.
    pub(super) fn invalidate_diff_find(&mut self) {
        if let Some(find) = &mut self.diff_find {
            find.rows_changed = true;
        }
    }

    /// What Find searches now: the shown diff's files in its order, with
    /// their diffs and the layout.
    fn diff_find_scope(&self) -> DiffFindScope {
        let files = self
            .shown_file_order()
            .into_iter()
            .filter_map(|file| {
                let diff = self.loaded_files().get(file)?.diff.clone();
                Some(ScopedFile { file, diff })
            })
            .collect();
        DiffFindScope::new(self.diff_settings.layout, files)
    }

    /// Searches again after rows were rebuilt, when the shown files, their
    /// diffs or the layout changed; folding, comments and the like change
    /// none of them, so nothing runs.
    fn rescope_diff_find(&mut self, cx: &mut Context<Self>) {
        let scope = self.diff_find_scope();
        let Some(find) = &mut self.diff_find else {
            return;
        };
        find.rows_changed = false;
        if scope.is_same_as(&find.searched) {
            return;
        }
        // A search still running keeps its start; otherwise the selection stays.
        let start = find
            .search
            .as_ref()
            .map_or(DiffFindStart::Keep, |search| search.start);
        self.search_diff(scope, start, cx);
    }

    /// Searches for a changed query from the selected match, else from the
    /// reader's place in the current file.
    fn search_diff_for_query(&mut self, cx: &mut Context<Self>) {
        let place = self.selected_match_place().or_else(|| self.reader_place());
        if let Some(find) = &mut self.diff_find {
            // The old query's ranges must not be drawn for the new one.
            find.matches = DiffFindMatches::default();
            find.current = 0;
        }
        self.search_diff(self.diff_find_scope(), DiffFindStart::At(place), cx);
    }

    /// Searches `scope` off the window thread, replacing any search still
    /// running; the result selects as `start` says.
    fn search_diff(&mut self, scope: DiffFindScope, start: DiffFindStart, cx: &mut Context<Self>) {
        let Some(find) = &mut self.diff_find else {
            return;
        };
        find.search = None;
        find.searched = scope.clone();
        let query = find.input.read(cx).text().to_owned();
        if query.is_empty() {
            find.matches = DiffFindMatches::default();
            find.current = 0;
            cx.notify();
            return;
        }

        // Scan in the background; a dropped search never applies its result.
        let (cancel, is_cancelled) = RunCancel::new();
        let task = cx.spawn(async move |detail, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { DiffFindMatches::search(scope, &query, &is_cancelled) })
                .await;
            let Some(matches) = found else {
                return;
            };
            detail
                .update(cx, |detail, cx| {
                    detail.show_diff_matches(matches, start, cx);
                })
                .ok();
        });
        find.search = Some(DiffFindSearch {
            start,
            _task: task,
            _cancel: cancel,
        });
        cx.notify();
    }

    /// Takes a finished search's matches and selects as `start` says.
    fn show_diff_matches(
        &mut self,
        matches: DiffFindMatches,
        start: DiffFindStart,
        cx: &mut Context<Self>,
    ) {
        let Some(find) = &mut self.diff_find else {
            return;
        };
        find.current = start.select_in(&matches, &find.matches, find.current);
        find.matches = matches;
        find.search = None;
        self.reveal_diff_match(start.reveal(), cx);
        cx.notify();
    }

    /// The selected match's place, for a refined query to start from.
    fn selected_match_place(&self) -> Option<DiffFindPlace> {
        let found = self.diff_find.as_ref()?.current_match()?;
        Some(DiffFindPlace {
            file: found.file,
            within: PlaceInFile::At(found.order),
        })
    }

    /// Where the reader is: the current file (`current_file`), at the row
    /// at the top of the diff when that row is in it, else at its start.
    fn reader_place(&self) -> Option<DiffFindPlace> {
        let file = self.current_file()?;
        let range = self.rows().file_range(file)?;
        let top = self.list().logical_scroll_top().item_ix;
        let within = match top.checked_sub(range.start) {
            Some(offset) if range.contains(&top) => {
                PlaceInFile::of_row(self.rows().rows_in(range), offset)
            }
            Some(_) | None => PlaceInFile::Start,
        };
        Some(DiffFindPlace { file, within })
    }

    /// Steps to the next or previous occurrence across all files, wrapping
    /// at either end; a selected match still folded away is shown first.
    pub(super) fn move_diff_match(
        &mut self,
        direction: FileDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = self.decide_find_step();
        let Some(find) = &mut self.diff_find else {
            return;
        };
        find.input.read(cx).focus(window);
        let count = find.matches.len();
        if count == 0 {
            return;
        }
        match step {
            FindStep::ShowSelected => {}
            FindStep::Advance => {
                find.current = match direction {
                    FileDirection::Next => (find.current + 1) % count,
                    FileDirection::Previous => find.current.checked_sub(1).unwrap_or(count - 1),
                };
            }
        }
        self.reveal_diff_match(DiffFindReveal::UnfoldAndScroll, cx);
        cx.notify();
    }

    /// Whether an explicit step shows the selected match first (it waits
    /// in a collapsed file) or moves on (it has a row, or none can be had).
    fn decide_find_step(&self) -> FindStep {
        let Some(found) = self.diff_find.as_ref().and_then(DiffFind::current_match) else {
            return FindStep::Advance;
        };
        match self.decide_match_reveal(found) {
            MatchReveal::UnfoldFile => FindStep::ShowSelected,
            MatchReveal::Row(_) | MatchReveal::Unreachable => FindStep::Advance,
        }
    }

    /// How the diff reaches `found`: its row, its collapsed file first, or
    /// not at all. Matches kept while a rescope search runs may name a file
    /// that just left the diff; that file's fold is never touched.
    fn decide_match_reveal(&self, found: &DiffFindMatch) -> MatchReveal {
        let layout = self.diff_settings.layout;
        let is_current_diff = self.loaded_files().get(found.file).is_some_and(|loaded| {
            self.diff_find
                .as_ref()
                .is_some_and(|find| find.matches.were_found_in(found.file, &loaded.diff, layout))
        });
        let is_shown = self.rows().file_start(found.file).is_some();
        if !(is_current_diff && is_shown) {
            return MatchReveal::Unreachable;
        }
        if let Some(row) = self.row_of_match(found) {
            return MatchReveal::Row(row);
        }
        if self.is_diff_file_folded(found.file) {
            MatchReveal::UnfoldFile
        } else {
            MatchReveal::Unreachable
        }
    }

    /// Shows the selected match as far as `reveal` allows: brings its row
    /// into layout, for an explicit step expanding its collapsed file first
    /// (a viewed file stays viewed); the code cell then reveals the exact
    /// occurrence. Typing never expands a file.
    fn reveal_diff_match(&mut self, reveal: DiffFindReveal, cx: &mut Context<Self>) {
        let Some(found) = self
            .diff_find
            .as_ref()
            .and_then(DiffFind::current_match)
            .cloned()
        else {
            return;
        };
        let row = match (self.decide_match_reveal(&found), reveal) {
            (
                MatchReveal::Row(row),
                DiffFindReveal::ScrollIfShown | DiffFindReveal::UnfoldAndScroll,
            ) => row,
            (MatchReveal::UnfoldFile, DiffFindReveal::UnfoldAndScroll) => {
                self.unfold_diff_file(found.file, cx);
                let Some(row) = self.row_of_match(&found) else {
                    return;
                };
                row
            }
            (_, DiffFindReveal::Stay)
            | (MatchReveal::UnfoldFile, DiffFindReveal::ScrollIfShown)
            | (MatchReveal::Unreachable, _) => return,
        };
        let Some(find) = &self.diff_find else { return };
        find.reveal.request();
        let list = self.list();
        if !list
            .bounds_for_item(row)
            .is_some_and(|bounds| bounds.intersects(&list.viewport_bounds()))
        {
            list.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
        }
    }

    /// The row showing `found`'s line in its column, if its file shows it.
    pub(super) fn row_of_match(&self, found: &DiffFindMatch) -> Option<usize> {
        let range = self.rows().file_range(found.file)?;
        let start = range.start;
        self.rows()
            .rows_in(range)
            .iter()
            .position(|row| match *row {
                DetailRow::UnifiedLine { hunk, line, .. } => {
                    found.side == DiffSide::Unified && hunk == found.hunk() && line == found.line
                }
                DetailRow::SplitLine { hunk, row, .. } => {
                    let shown = match found.side {
                        DiffSide::Old => row.old,
                        DiffSide::New => row.new,
                        DiffSide::Unified => None,
                    };
                    hunk == found.hunk() && shown == Some(found.line)
                }
                _ => false,
            })
            .map(|offset| start + offset)
    }

    /// Whether file `file` is collapsed in the shown diff (a guided step
    /// keeps its own folds).
    fn is_diff_file_folded(&self, file: usize) -> bool {
        if self.guided_diff_active() {
            return !self.walkthrough.group_diff.expanded.contains(&file);
        }
        self.loaded_files()
            .get(file)
            .is_some_and(|loaded| self.file_review.state_of(loaded).is_collapsed)
    }

    /// Expands file `file` the way a click on its header does, so the fold
    /// bookkeeping stays right and its viewed mark is untouched.
    fn unfold_diff_file(&mut self, file: usize, cx: &mut Context<Self>) {
        if self.guided_diff_active() {
            self.toggle_group_file(file, cx);
        } else {
            self.toggle_file_collapsed(file, cx);
        }
    }

    /// Dismisses the field (Escape, Done) and returns keyboard focus to the diff.
    pub(super) fn close_diff_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_diff_find(DiffFindEnd::Dismissed);
        window.focus(self.focus());
        cx.notify();
    }

    /// Closes Find for `end`, one of the only reasons it closes; a running
    /// search is dropped with it.
    pub(super) fn end_diff_find(&mut self, end: DiffFindEnd) {
        match end {
            DiffFindEnd::Dismissed | DiffFindEnd::ReviewChanged | DiffFindEnd::TargetGone => {
                self.diff_find = None;
            }
        }
    }
}
