use gpui::{Div, FontWeight, div, prelude::*, px, relative};
use qd_github::PullRequestDiffStats;

use crate::controls::NumberFlow;
use crate::count_as_f32::count_as_f32;
use crate::theme;

/// Summary diff size and local viewed progress for one sidebar pull request row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RowProgress {
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    pub viewed_count: usize,
}

impl RowProgress {
    pub(super) fn new(stats: PullRequestDiffStats, viewed_count: usize) -> Self {
        let clamped_viewed = usize::try_from(stats.changed_files)
            .map_or(viewed_count, |total| viewed_count.min(total));
        Self {
            additions: stats.additions,
            deletions: stats.deletions,
            changed_files: stats.changed_files,
            viewed_count: clamped_viewed,
        }
    }

    pub(super) fn is_complete(self) -> bool {
        self.changed_files > 0 && u64::try_from(self.viewed_count).unwrap_or(u64::MAX) >= self.changed_files
    }

    pub(super) fn fraction(self) -> f32 {
        if self.changed_files == 0 || self.viewed_count == 0 {
            return 0.;
        }
        if self.is_complete() {
            return 1.;
        }
        let total = usize::try_from(self.changed_files).unwrap_or(usize::MAX).max(1);
        (count_as_f32(self.viewed_count) / count_as_f32(total)).clamp(0., 1.)
    }

    /// Hover tooltip summary line, e.g. `"8 files · +312 −48 · 3/8 viewed"`.
    pub(super) fn tooltip_summary(self) -> String {
        let unit = if self.changed_files == 1 {
            "file"
        } else {
            "files"
        };
        format!(
            "{} {unit} · +{} −{} · {}/{} viewed",
            self.changed_files, self.additions, self.deletions, self.viewed_count, self.changed_files
        )
    }
}

/// Formats line counts compactly for narrow sidebar rows (`12`, `340`, `1.4k`, `12k`).
pub(super) fn format_compact_count(count: u64) -> String {
    if count >= 10_000 {
        format!("{}k", count / 1000)
    } else if count >= 1000 {
        let tenths = (count + 50) / 100;
        format!("{}.{}k", tenths / 10, tenths % 10)
    } else {
        count.to_string()
    }
}

/// `[CHG-009]` V3 Stronger Tint left-to-right background viewed fill:
/// straight vertical neutral wash while in progress, quiet green once 100% viewed.
pub(super) fn render_viewed_progress_backdrop(
    progress: Option<RowProgress>,
    is_selected: bool,
) -> Option<Div> {
    let progress = progress?;
    let fraction = progress.fraction();
    if fraction <= 0. {
        return None;
    }
    let color = match (progress.is_complete(), is_selected) {
        (false, false) => theme::queue_progress_bg(),
        (false, true) => theme::queue_progress_selected_bg(),
        (true, false) => theme::queue_progress_done_bg(),
        (true, true) => theme::queue_progress_done_selected_bg(),
    };
    Some(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(relative(fraction))
            .bg(color),
    )
}

/// `[CHG-009]` L4 dedicated metrics subline:
/// left `N files / V/N files / ✓ N files`, right `+add −del`.
pub(super) fn render_metrics_subline(progress: RowProgress, is_selected: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .min_w_0()
        .line_height(px(14.))
        .children(render_viewed_label(progress, is_selected))
        .child(div().flex_1().min_w(px(4.)))
        .child(render_diff_counts(progress))
}

fn render_viewed_label(progress: RowProgress, is_selected: bool) -> Option<Div> {
    if progress.changed_files == 0 {
        return None;
    }
    let unit = if progress.changed_files == 1 {
        "file"
    } else {
        "files"
    };
    let (text, color, weight) = if progress.is_complete() {
        (
            format!("✓ {} {unit}", progress.changed_files),
            theme::success(),
            FontWeight::SEMIBOLD,
        )
    } else if progress.viewed_count > 0 {
        (
            format!("{}/{} {unit}", progress.viewed_count, progress.changed_files),
            if is_selected {
                theme::selected_meta()
            } else {
                theme::muted()
            },
            FontWeight::MEDIUM,
        )
    } else {
        (
            format!("{} {unit}", progress.changed_files),
            if is_selected {
                theme::selected_meta()
            } else {
                theme::subtle()
            },
            FontWeight::NORMAL,
        )
    };
    Some(
        div()
            .flex_none()
            .font_family(theme::MONO_FONT)
            .text_size(px(10.))
            .line_height(px(14.))
            .font_weight(weight)
            .text_color(color)
            .child(NumberFlow::label(text)),
    )
}

fn render_diff_counts(progress: RowProgress) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(5.))
        .font_family(theme::MONO_FONT)
        .text_size(px(10.5))
        .line_height(px(14.))
        .child(
            div()
                .text_color(theme::added())
                .child(NumberFlow::label(format!(
                    "+{}",
                    format_compact_count(progress.additions)
                ))),
        )
        .child(
            div()
                .text_color(theme::removed())
                .child(NumberFlow::label(format!(
                    "−{}",
                    format_compact_count(progress.deletions)
                ))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_counts_format_thousands_cleanly() {
        assert_eq!(format_compact_count(0), "0");
        assert_eq!(format_compact_count(42), "42");
        assert_eq!(format_compact_count(999), "999");
        assert_eq!(format_compact_count(1000), "1.0k");
        assert_eq!(format_compact_count(1420), "1.4k");
        assert_eq!(format_compact_count(12_300), "12k");
    }

    #[test]
    fn row_progress_clamps_viewed_count_and_marks_completion() {
        let stats = PullRequestDiffStats {
            additions: 120,
            deletions: 30,
            changed_files: 4,
        };
        let partial = RowProgress::new(stats, 2);
        assert!(!partial.is_complete());
        assert!((partial.fraction() - 0.5).abs() < f32::EPSILON);

        let complete = RowProgress::new(stats, 6);
        assert_eq!(complete.viewed_count, 4);
        assert!(complete.is_complete());
        assert!((complete.fraction() - 1.0).abs() < f32::EPSILON);
    }
}
