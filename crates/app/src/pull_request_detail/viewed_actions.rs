use gpui::Context;

use super::pull_request_detail::PullRequestDetail;
use super::viewed_change::ViewedChange;

impl PullRequestDetail {
    /// Applies one explicit bulk action and remembers only the files it
    /// changes. Unmarking (Reset viewed, a folder or group unmark) also drops
    /// the outdated marks of files flagged as changed since viewed: locally,
    /// not sent to GitHub, and not restored by Undo.
    pub(super) fn set_files_viewed(
        &mut self,
        indices: &[usize],
        viewed: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.review_scope().cloned() else {
            return;
        };
        self.viewed_undo.clear();
        let mut toggles = Vec::new();
        let mut outdated = Vec::new();
        for index in indices {
            let Some(file) = self.loaded_files().get(*index).cloned() else {
                continue;
            };
            // Unmarking also drops a mark made for an older patch, so the file is not flagged again.
            if !viewed && let Some(forgotten) = self.file_review.forget_outdated_mark(&file) {
                outdated.push(forgotten);
            }
            let before = self.file_review.state_of(&file);
            if let Some(toggle) = self.file_review.set_viewed(&file, viewed) {
                self.viewed_undo.push(ViewedChange {
                    filename: file.filename().into(),
                    fingerprint: file.fingerprint,
                    was_viewed: before.is_viewed,
                    was_collapsed: before.is_collapsed,
                });
                toggles.push(toggle);
            }
        }
        // Save them together: the GitHub send is scheduled once for the action.
        self.record_viewed_toggles(toggles, &scope, cx);
        // Outdated rows go locally only: GitHub dropped its own mark when the file changed.
        for forgotten in outdated {
            forgotten.record(scope.clone(), cx);
        }
        self.refresh_prompt_filter_markable();
        self.rebuild_rows(self.anchor_at_top());
        cx.notify();
    }

    /// Restores marks and folds, ignoring any file replaced by a newer patch.
    pub(super) fn undo_viewed_files(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.review_scope().cloned() else {
            return;
        };
        let changes = std::mem::take(&mut self.viewed_undo);
        let mut toggles = Vec::new();
        for change in changes {
            let file = self
                .loaded_files()
                .iter()
                .find(|file| {
                    file.filename() == change.filename && file.fingerprint == change.fingerprint
                })
                .cloned();
            if let Some(file) = file
                && let Some(toggle) = change.restore(&file, &mut self.file_review)
            {
                toggles.push(toggle);
            }
        }
        // Save them together: the GitHub send is scheduled once for the Undo.
        self.record_viewed_toggles(toggles, &scope, cx);
        self.refresh_prompt_filter_markable();
        self.rebuild_rows(self.anchor_at_top());
        cx.notify();
    }
}
