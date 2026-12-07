use std::collections::HashSet;

use qd_github::PullRequest;

use super::queue_lists::QueueLists;
use super::restore_phase::RestorePhase;

/// Where a selection saved before the relaunch is found, before
/// [`super::selection_restore::SelectionRestore`] decides what to do with it.
#[derive(Debug, PartialEq, Eq)]
pub enum SavedSelectionLookup<'lists> {
    /// In a regular list: restored as picked from it.
    Listed(&'lists PullRequest),
    /// Among those opened by number or link: restored as opened.
    Opened(&'lists PullRequest),
    /// Only among the pinned ones (and read, not a placeholder): restored as pinned.
    Pinned(&'lists PullRequest),
    /// A pin not read yet (a placeholder: nothing to show), which the read
    /// of the pins running now asks for: restored if it brings it.
    PinBeingRead,
    /// In no list, at launch: it may be cached on its own (a stack layer
    /// opened from the map), so the cache is asked.
    CachedAlone,
    /// In no list after the refresh started: not there (yet).
    Missing,
}

impl<'lists> SavedSelectionLookup<'lists> {
    /// Looks for pull request `id` in `lists`, the opened ones, the pinned
    /// ones (a placeholder only while `pins_being_read` holds it), then (at
    /// launch only) leaves it to the cache.
    pub fn find(
        lists: &'lists QueueLists,
        id: u64,
        phase: RestorePhase,
        pins_being_read: &HashSet<u64>,
    ) -> Self {
        let listed = lists.find_by_id(id);
        let opened = lists.find_opened(id);
        // A pin not read yet (its cached row went) is nothing to show; a read may bring it.
        let pinned = match (lists.find_pinned(id), lists.is_pin_placeholder(id)) {
            (Some(pinned), false) => PinnedEntry::Read(pinned),
            (Some(_), true) if pins_being_read.contains(&id) => PinnedEntry::BeingRead,
            (Some(_), true) | (None, _) => PinnedEntry::Unknown,
        };
        match (listed, opened, pinned, phase) {
            (Some(listed), _, _, _) => Self::Listed(listed),
            (None, Some(opened), _, _) => Self::Opened(opened),
            (None, None, PinnedEntry::Read(pinned), _) => Self::Pinned(pinned),
            (None, None, PinnedEntry::BeingRead, _) => Self::PinBeingRead,
            (None, None, PinnedEntry::Unknown, RestorePhase::Cached) => Self::CachedAlone,
            (
                None,
                None,
                PinnedEntry::Unknown,
                RestorePhase::Refreshing | RestorePhase::Refreshed | RestorePhase::Unavailable,
            ) => Self::Missing,
        }
    }
}

/// What the pins know of the saved selection.
enum PinnedEntry<'lists> {
    /// Pinned and read: it can be shown.
    Read(&'lists PullRequest),
    /// Pinned, not read yet, and the read running now asks for it.
    BeingRead,
    /// Not pinned, or a placeholder no read asks for.
    Unknown,
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;

    fn pull_request(id: u64, state: PullRequestState) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: String::new(),
            body: None,
            author: User {
                login: String::new(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state,
            created_at: String::new(),
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    /// A saved selection in a regular list is restored as listed, in every phase.
    #[test]
    fn listed_selection_is_found_listed() {
        let lists = QueueLists {
            authored: vec![pull_request(1, PullRequestState::Open)],
            ..QueueLists::default()
        };
        for phase in [RestorePhase::Cached, RestorePhase::Refreshed] {
            assert_eq!(
                SavedSelectionLookup::find(&lists, 1, phase, &HashSet::new()),
                SavedSelectionLookup::Listed(&lists.authored[0])
            );
        }
    }

    /// A saved selection among the opened ones (merged, say) is restored as
    /// opened, at launch and after the refresh alike.
    #[test]
    fn opened_selection_is_found_opened() {
        let lists = QueueLists {
            opened: vec![pull_request(2, PullRequestState::Merged)],
            ..QueueLists::default()
        };
        for phase in [
            RestorePhase::Cached,
            RestorePhase::Refreshing,
            RestorePhase::Refreshed,
            RestorePhase::Unavailable,
        ] {
            assert_eq!(
                SavedSelectionLookup::find(&lists, 2, phase, &HashSet::new()),
                SavedSelectionLookup::Opened(&lists.opened[0])
            );
        }
    }

    /// A saved selection only the pins hold (merged, say) is restored as
    /// pinned in every phase.
    #[test]
    fn pinned_selection_is_found_pinned() {
        let lists = QueueLists {
            pinned: vec![pull_request(4, PullRequestState::Merged)],
            ..QueueLists::default()
        };
        for phase in [RestorePhase::Cached, RestorePhase::Refreshed] {
            assert_eq!(
                SavedSelectionLookup::find(&lists, 4, phase, &HashSet::new()),
                SavedSelectionLookup::Pinned(&lists.pinned[0])
            );
        }
    }

    /// In no list, the cache is asked at launch only.
    #[test]
    fn unlisted_selection_asks_the_cache_at_launch_only() {
        let lists = QueueLists::default();
        assert_eq!(
            SavedSelectionLookup::find(&lists, 3, RestorePhase::Cached, &HashSet::new()),
            SavedSelectionLookup::CachedAlone
        );
        assert_eq!(
            SavedSelectionLookup::find(&lists, 3, RestorePhase::Refreshed, &HashSet::new()),
            SavedSelectionLookup::Missing
        );
    }

    /// A pin not read yet waits while the read of the pins asks for it;
    /// with no read asking, it is as missing as a pull request in no list.
    #[test]
    fn a_placeholder_pin_waits_only_for_its_read() {
        let mut lists = QueueLists {
            pinned: vec![pull_request(5, PullRequestState::Open)],
            ..QueueLists::default()
        };
        lists.pin_placeholders.insert(5);
        assert_eq!(
            SavedSelectionLookup::find(&lists, 5, RestorePhase::Refreshed, &[5].into()),
            SavedSelectionLookup::PinBeingRead
        );
        assert_eq!(
            SavedSelectionLookup::find(&lists, 5, RestorePhase::Refreshed, &HashSet::new()),
            SavedSelectionLookup::Missing
        );
        assert_eq!(
            SavedSelectionLookup::find(&lists, 5, RestorePhase::Cached, &HashSet::new()),
            SavedSelectionLookup::CachedAlone
        );
    }
}
