use std::time::{Duration, Instant};

/// How long an opened pull request's re-read (or its opening) counts as fresh.
const REREAD_INTERVAL: Duration = Duration::from_secs(60);

/// Whether picking an opened pull request (or settling the launch with one
/// selected) asks GitHub for its issue again (1 core request) to bring its
/// title, state and `updated_at` up to date.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenedReread {
    /// Ask now: not read this session (what the cache had may be days
    /// old), or picked anew and read over a minute ago.
    Now,
    /// It was the selection already and read this session (a second click
    /// or Return on it).
    AlreadySelected,
    /// It was read within the last minute.
    Fresh,
}

impl OpenedReread {
    /// Decides from whether it was the selection before the pick and when
    /// it was last read from GitHub this session (`None`: not yet), at `now`.
    pub fn decide(was_selected: bool, last_read: Option<Instant>, now: Instant) -> Self {
        let is_fresh = last_read
            .is_some_and(|read_at| now.saturating_duration_since(read_at) < REREAD_INTERVAL);
        match (last_read, was_selected, is_fresh) {
            (None, _, _) | (Some(_), false, false) => Self::Now,
            (Some(_), true, _) => Self::AlreadySelected,
            (Some(_), false, true) => Self::Fresh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Never read, or read over a minute ago, and newly picked: read now.
    #[test]
    fn reads_a_newly_picked_stale_one() {
        let now = Instant::now();
        assert_eq!(OpenedReread::decide(false, None, now), OpenedReread::Now);
        let long_ago = now.checked_sub(Duration::from_secs(61)).unwrap();
        assert_eq!(
            OpenedReread::decide(false, Some(long_ago), now),
            OpenedReread::Now
        );
    }

    /// Not read this session: read, even when it is the selection already
    /// (one restored at launch).
    #[test]
    fn reads_one_not_read_this_session() {
        let now = Instant::now();
        assert_eq!(OpenedReread::decide(true, None, now), OpenedReread::Now);
    }

    /// Already the selection and read this session, or read within the
    /// minute: no request.
    #[test]
    fn skips_a_selected_or_fresh_one() {
        let now = Instant::now();
        let long_ago = now.checked_sub(Duration::from_secs(600)).unwrap();
        assert_eq!(
            OpenedReread::decide(true, Some(long_ago), now),
            OpenedReread::AlreadySelected
        );
        let just_now = now.checked_sub(Duration::from_secs(59)).unwrap();
        assert_eq!(
            OpenedReread::decide(false, Some(just_now), now),
            OpenedReread::Fresh
        );
    }
}
