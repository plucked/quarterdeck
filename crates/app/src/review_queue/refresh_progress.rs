use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use qd_github::SyncProgress;

/// Minimum visible fill fraction once a sync starts so the progress bar gives
/// immediate feedback before the first HTTP response returns.
const MIN_VISIBLE_FRACTION: f32 = 0.08;

/// Thread-safe `(completed, total)` step counter shared between a background
/// GitHub refresh task and the top bar's Refresh pill. `total` may grow mid-sync
/// as additional pages or GraphQL lookup batches are discovered.
#[derive(Clone, Default)]
pub struct RefreshProgress(Arc<ProgressCounters>);

#[derive(Default)]
struct ProgressCounters {
    completed: AtomicU32,
    total: AtomicU32,
}

impl RefreshProgress {
    /// Starts a refresh with `initial_total` known steps (clamped to at least 1).
    pub fn start(initial_total: u32) -> Self {
        Self(Arc::new(ProgressCounters {
            completed: AtomicU32::new(0),
            total: AtomicU32::new(initial_total.max(1)),
        }))
    }

    /// Applies one `SyncProgress` event from `qd_github`.
    pub fn record(&self, step: SyncProgress) {
        match step {
            SyncProgress::Discovered(count) => self.discover(count),
            SyncProgress::Completed(count) => self.complete(count),
        }
    }

    /// Adds newly discovered steps to the denominator.
    pub fn discover(&self, count: u32) {
        if count > 0 {
            self.0.total.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Marks `count` steps finished.
    pub fn complete(&self, count: u32) {
        if count > 0 {
            self.0.completed.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Snapshot of `(completed, total)` steps (with `completed <= total`).
    pub fn snapshot(&self) -> (u32, u32) {
        let total = self.0.total.load(Ordering::Relaxed).max(1);
        let completed = self.0.completed.load(Ordering::Relaxed).min(total);
        (completed, total)
    }

    /// Visual fill fraction in `[MIN_VISIBLE_FRACTION, 1.0]`.
    pub fn fraction(&self) -> f32 {
        let (completed, total) = self.snapshot();
        #[allow(clippy::cast_precision_loss)]
        let raw = (completed as f32) / (total as f32);
        raw.clamp(MIN_VISIBLE_FRACTION, 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_total_when_more_work_is_discovered_and_clamps_fraction() {
        let progress = RefreshProgress::start(3);
        assert_eq!(progress.snapshot(), (0, 3));
        assert!((progress.fraction() - MIN_VISIBLE_FRACTION).abs() < f32::EPSILON);

        progress.complete(2);
        assert_eq!(progress.snapshot(), (2, 3));
        assert!((progress.fraction() - (2. / 3.)).abs() < 0.001);

        // Discovering 3 more batches legitimately steps the fraction back from 2/3 to 2/6.
        progress.record(SyncProgress::Discovered(3));
        assert_eq!(progress.snapshot(), (2, 6));
        assert!((progress.fraction() - (2. / 6.)).abs() < 0.001);

        progress.record(SyncProgress::Completed(4));
        assert_eq!(progress.snapshot(), (6, 6));
        assert!((progress.fraction() - 1.).abs() < f32::EPSILON);
    }
}
