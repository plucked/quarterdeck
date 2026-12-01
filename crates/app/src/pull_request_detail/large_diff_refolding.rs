use qd_cache::LargeDiffs;

use super::changed_files::ChangedFiles;
use super::pull_request_detail::PullRequestDetail;

impl PullRequestDetail {
    /// Follows a change of the Large diffs setting from `previous` to the
    /// current one in the open review, as `FileReviewState::refold_large_diffs`
    /// decides; returns whether any file folded or unfolded, so the rows
    /// need rebuilding.
    pub(super) fn refold_large_diffs(&mut self, previous: LargeDiffs) -> bool {
        let large_diffs = self.diff_settings.large_diffs;
        if previous == large_diffs {
            return false;
        }
        // The files and the fold state are borrowed apart: no list of up to
        // 17k files is copied.
        let files = self
            .changed_files
            .as_ref()
            .map_or(&[][..], ChangedFiles::loaded);
        self.file_review.refold_large_diffs(files, large_diffs)
    }
}
