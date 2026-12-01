use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cancels background work when dropped, by setting a flag the work looks
/// at: an agent run's blocking loops (the checkout's git, then the agent)
/// at least every 200 ms, stopping their process (`SIGTERM`, then `SIGKILL`
/// after 2 s); a Find scan between files. Held next to the work's task, so
/// replacing or dropping it also stops the work (dropping the task alone
/// would leave a blocking loop running).
pub struct RunCancel(Arc<AtomicBool>);

impl RunCancel {
    /// A guard and the flag it sets, for the run.
    pub fn new() -> (Self, Arc<AtomicBool>) {
        let flag = Arc::new(AtomicBool::new(false));
        (Self(flag.clone()), flag)
    }
}

impl Drop for RunCancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
