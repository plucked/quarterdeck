use gpui::{Context, Window};
use qd_cache::PanelVisibility;

use super::ReviewQueue;
use super::first_result::FirstResult;
use super::queue_row::QueueRow;
use crate::app_commands::FindPullRequest;
use crate::text_area::TextAreaEvent;

impl ReviewQueue {
    /// Handles the search field: typing narrows the tabs (never changing
    /// the selection; a typed query also cancels the pending startup pick
    /// and clears an earlier open's failure), Escape clears a typed query
    /// or, with none, gives the keys back to the queue, Return opens the
    /// first result.
    pub(super) fn on_search_field_event(
        &mut self,
        event: TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Changed => {
                let text = self.search_input().read(cx).text().to_owned();
                let was_searching = !self.search.query().is_empty();
                if self.search.set_query(&text) {
                    // A new search starts with every group open; clearing it brings the saved folds back.
                    let is_searching = !self.search.query().is_empty();
                    if was_searching != is_searching {
                        self.reset_search_folds();
                    }
                    // Someone typing a search is choosing: the startup pick may not switch tabs under them.
                    if !self.search.query().is_empty() {
                        self.startup_selection_pending = false;
                    }
                    self.open_error = None;
                    self.update_search();
                    self.rebuild_rows();
                    cx.notify();
                }
            }
            TextAreaEvent::Cancel => {
                if self.search_input().read(cx).text().is_empty() {
                    self.focus_queue(window);
                } else {
                    self.search_input()
                        .update(cx, |input, cx| input.set_text(String::new(), cx));
                }
            }
            TextAreaEvent::Submit => self.open_first_result(window, cx),
            TextAreaEvent::LayoutChanged
            | TextAreaEvent::FormattingChanged
            | TextAreaEvent::SubmitNow => {}
        }
    }

    /// Handles the `FindPullRequest` action (cmd-k, Edit menu): shows the
    /// sidebar (leaving Focus Mode) and puts the keys in the search field.
    pub(super) fn on_find_pull_request(
        &mut self,
        _: &FindPullRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.detail().read(cx).is_focus_mode() {
            self.toggle_focus_mode(window, cx);
        }
        if self.sidebar_visibility() == PanelVisibility::Hidden {
            self.toggle_sidebar(cx);
        }
        self.search_input().read(cx).focus(window);
    }

    /// Opens what Return in the search field asks for, with a query only
    /// ([`FirstResult::decide`]); a pick hands the keys back to the queue
    /// at once, an opening once its selection lands.
    fn open_first_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.query().is_empty() {
            return;
        }
        // A pin not read yet is no result: its reference goes to its "Open …" row.
        let shown = self.shown_pull_requests();
        let tab = self.tab();
        let opened = &self.lists.opened;
        let first = FirstResult::decide(self.rows(), self.search.query(), |row| match row {
            QueueRow::PullRequest(index)
            | QueueRow::Layer {
                listed: Some(index),
                ..
            } => shown.selectable_at(tab, *index),
            QueueRow::Opened(index) => opened.get(*index),
            _ => None,
        });
        match first {
            FirstResult::Shown(index) => {
                self.select(index, cx);
                self.leave_search_field(window, cx);
            }
            FirstResult::Opened(id) => {
                self.select_opened(id, cx);
                self.leave_search_field(window, cx);
            }
            FirstResult::TabTarget(index) => self.show_tab_target(index, window, cx),
            FirstResult::OpenTarget(index) => self.open_target_at(index, window, cx),
            FirstResult::Nothing => {}
        }
    }

    /// Carries out the search's "Show … in To review" row at `index` (a click,
    /// or Return): switches to that tab and selects the pull request there,
    /// then gives the keys back to the queue. Nothing when that tab no
    /// longer shows it as itself (a pin not read yet is no target).
    pub(super) fn show_tab_target(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.tab_target(index).cloned() else {
            return;
        };
        let Some(pull_request) = self
            .shown_pull_requests()
            .selectable_in(target.tab)
            .find(|pull_request| pull_request.id == target.pull_request_id)
            .cloned()
        else {
            return;
        };
        self.show_tab(target.tab, cx);
        let origin = self.origin_of_row(pull_request.id);
        self.select_pull_request(pull_request, origin, cx);
        self.leave_search_field(window, cx);
    }
}
