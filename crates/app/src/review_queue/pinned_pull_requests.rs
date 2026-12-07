use qd_cache::PinnedPullRequest;
use qd_github::PullRequest;

use super::pin_placeholder::pin_placeholder;
use super::pin_toggle::PinToggle;
use super::queue_lists::QueueLists;
use crate::listed_copy::{copy_after_read, listed_copy};

/// The rules of the Pinned list: pull requests the viewer pinned by hand
/// (from any tab, the Opened group or a stack layer; merged and closed ones
/// too), in the order they were pinned (a new pin goes last), each once, at
/// most [`super::pin_toggle::MAX_PINNED`] (one more is refused, never an
/// older one dropped). The hidden branch rules and the Others filters leave
/// them: they were chosen by hand. A pin stays until it is unpinned.
impl QueueLists {
    /// Pins `pull_request` or unpins it, as [`PinToggle::decide`] says;
    /// what was done (a refused pin changes nothing).
    pub fn toggle_pin(&mut self, pull_request: &PullRequest) -> PinToggle {
        let position = self
            .pinned
            .iter()
            .position(|pinned| pinned.id == pull_request.id);
        let toggle = PinToggle::decide(position, self.pinned.len());
        match toggle {
            PinToggle::Pin => self.pinned.push(pull_request.clone()),
            PinToggle::Unpin => {
                self.unpin(pull_request.id);
            }
            PinToggle::RefusedAtCap => {}
        }
        toggle
    }

    /// Takes the pin of pull request `id` out; whether it was pinned.
    pub fn unpin(&mut self, id: u64) -> bool {
        let before = self.pinned.len();
        self.pinned.retain(|pinned| pinned.id != id);
        self.pin_placeholders.remove(&id);
        self.pinned.len() != before
    }

    /// The pinned pull request with id `id`.
    pub fn find_pinned(&self, id: u64) -> Option<&PullRequest> {
        self.pinned.iter().find(|pinned| pinned.id == id)
    }

    /// Whether the pinned entry with id `id` is still a placeholder (its
    /// pull request not read since its cached row went).
    pub fn is_pin_placeholder(&self, id: u64) -> bool {
        self.pin_placeholders.contains(&id)
    }

    /// Replaces the pinned pull request with `pull_request`'s id in place
    /// (a newer version of it, a placeholder read at last); whether it was
    /// pinned.
    pub fn update_pinned(&mut self, pull_request: PullRequest) -> bool {
        let Some(pinned) = self
            .pinned
            .iter_mut()
            .find(|pinned| pinned.id == pull_request.id)
        else {
            return false;
        };
        self.pin_placeholders.remove(&pull_request.id);
        *pinned = pull_request;
        true
    }

    /// Takes `read`, a pinned pull request as a read of the pins brought
    /// it, into its pin: not when a regular list holds it (the list's copy
    /// is the one shown) or it is no longer pinned, and never undoing a
    /// merge or, unless the read is newer, a close known here
    /// ([`copy_after_read`]: a read asked before a finish here can answer
    /// after it). Whether the pin changed.
    pub fn take_pinned_read(&mut self, read: &PullRequest) -> bool {
        if self.find_by_id(read.id).is_some() {
            return false;
        }
        let Some(copy) = self
            .find_pinned(read.id)
            .and_then(|pinned| copy_after_read(pinned, read))
        else {
            return false;
        };
        self.update_pinned(copy)
    }

    /// Brings each pinned pull request a regular list holds (Mine, To
    /// review, reviewed, Others before its filters) up to that list's copy,
    /// a known merge or close kept ([`listed_copy`]): no request. Order
    /// kept; whether anything changed.
    pub fn reconcile_pinned(&mut self) -> bool {
        let reconciled: Vec<PullRequest> = self
            .pinned
            .iter()
            .map(|pinned| {
                self.find_by_id(pinned.id)
                    .map_or_else(|| pinned.clone(), |listed| listed_copy(pinned, listed))
            })
            .collect();
        let listed_placeholders: Vec<u64> = self
            .pin_placeholders
            .iter()
            .copied()
            .filter(|&id| self.find_by_id(id).is_some())
            .collect();
        let is_changed = reconciled != self.pinned || !listed_placeholders.is_empty();
        for id in listed_placeholders {
            self.pin_placeholders.remove(&id);
        }
        self.pinned = reconciled;
        is_changed
    }

    /// The pins as saved: each pinned pull request's id, repository and
    /// number, in pin order.
    pub fn pins(&self) -> Vec<PinnedPullRequest> {
        self.pinned
            .iter()
            .map(|pinned| PinnedPullRequest {
                id: pinned.id,
                repo: pinned.repo.clone(),
                number: pinned.number,
            })
            .collect()
    }

    /// The pinned pull requests known well enough to cache: the pinned
    /// list without its placeholders.
    pub fn pinned_to_cache(&self) -> Vec<PullRequest> {
        self.pinned
            .iter()
            .filter(|pinned| !self.is_pin_placeholder(pinned.id))
            .cloned()
            .collect()
    }

    /// Sets the pinned list from the saved `pins`, each from its cached row
    /// (`cached`), or a placeholder when the row is gone; every pin keeps
    /// its place. Nothing is dropped, so restoring never loses a pin.
    pub fn restore_pinned(
        &mut self,
        pins: &[PinnedPullRequest],
        mut cached: impl FnMut(&PinnedPullRequest) -> Option<PullRequest>,
    ) {
        self.pinned.clear();
        self.pin_placeholders.clear();
        for pin in pins {
            let pull_request = cached(pin).unwrap_or_else(|| {
                self.pin_placeholders.insert(pin.id);
                pin_placeholder(pin)
            });
            self.pinned.push(pull_request);
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestState, RepoRef, User};

    use super::*;
    use crate::review_queue::pin_toggle::MAX_PINNED;

    fn pull_request(id: u64) -> PullRequest {
        PullRequest {
            id,
            number: id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: format!("Gadget {id}"),
            body: None,
            author: User {
                login: "ana".into(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: PullRequestState::Open,
            created_at: String::new(),
            updated_at: "t1".into(),
            labels: Vec::new(),
            stack: None,
            branches: None,
            viewer_review: None,
            diff_stats: None,
        }
    }

    fn pinned_ids(lists: &QueueLists) -> Vec<u64> {
        lists.pinned.iter().map(|pinned| pinned.id).collect()
    }

    /// New pins go last; toggling a pinned one unpins it, the rest keep their order.
    #[test]
    fn pins_append_and_toggle_off() {
        let mut lists = QueueLists::default();
        for id in [3, 1, 2] {
            assert_eq!(lists.toggle_pin(&pull_request(id)), PinToggle::Pin);
        }
        assert_eq!(pinned_ids(&lists), [3, 1, 2]);
        assert_eq!(lists.toggle_pin(&pull_request(1)), PinToggle::Unpin);
        assert_eq!(pinned_ids(&lists), [3, 2]);
        assert!(lists.unpin(3));
        assert!(!lists.unpin(3));
        assert_eq!(pinned_ids(&lists), [2]);
    }

    /// At the cap a new pin is refused and no older pin goes; unpinning
    /// still works there.
    #[test]
    fn refuses_a_pin_at_the_cap() {
        let mut lists = QueueLists::default();
        for id in 1..=u64::try_from(MAX_PINNED).unwrap() {
            lists.toggle_pin(&pull_request(id));
        }
        assert_eq!(lists.toggle_pin(&pull_request(99)), PinToggle::RefusedAtCap);
        assert_eq!(lists.pinned.len(), MAX_PINNED);
        assert!(lists.find_pinned(1).is_some());
        assert!(lists.find_pinned(99).is_none());
        assert_eq!(lists.toggle_pin(&pull_request(1)), PinToggle::Unpin);
        assert_eq!(lists.toggle_pin(&pull_request(99)), PinToggle::Pin);
    }

    /// A pin whose cached row is gone keeps its place as a placeholder
    /// (`owner/name#number`, its link), not cached; a read replaces it.
    #[test]
    fn a_pin_without_a_row_is_a_placeholder() {
        let pins = [1, 2, 3].map(|id| PinnedPullRequest {
            id,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            number: id,
        });
        let mut lists = QueueLists::default();
        lists.restore_pinned(&pins, |pin| (pin.id != 2).then(|| pull_request(pin.id)));
        assert_eq!(pinned_ids(&lists), [1, 2, 3]);
        assert!(lists.is_pin_placeholder(2));
        let placeholder = lists.find_pinned(2).unwrap();
        assert_eq!(
            (placeholder.title.as_str(), placeholder.html_url.as_str()),
            ("", "https://github.com/octo/widgets/pull/2")
        );
        assert_eq!(
            lists
                .pinned_to_cache()
                .iter()
                .map(|pinned| pinned.id)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(lists.pins(), pins);

        // The read lands: in place, no longer a placeholder.
        assert!(lists.update_pinned(pull_request(2)));
        assert!(!lists.is_pin_placeholder(2));
        assert_eq!(lists.pinned[1].title, "Gadget 2");
        assert!(!lists.update_pinned(pull_request(9)));
    }

    /// A pinned one a list holds takes the list's copy (a placeholder
    /// too), except that a lagging list never undoes a merge known here;
    /// unlisted ones stay as they are.
    #[test]
    fn listed_pins_take_the_list_copy_but_keep_a_merge() {
        let mut lists = QueueLists::default();
        lists.restore_pinned(
            &[1, 2, 3].map(|id| PinnedPullRequest {
                id,
                repo: RepoRef {
                    owner: "octo".into(),
                    name: "widgets".into(),
                },
                number: id,
            }),
            |pin| (pin.id != 3).then(|| pull_request(pin.id)),
        );
        lists.pinned[0].state = PullRequestState::Merged;
        assert!(!lists.reconcile_pinned());

        // Mine still lists #1 open (lagging) with a new title; Others lists the placeholder #3.
        let mut lagging = pull_request(1);
        lagging.title = "Renamed".into();
        lists.authored.push(lagging);
        lists.others.push(pull_request(3));
        assert!(lists.reconcile_pinned());
        assert_eq!(
            (lists.pinned[0].state, lists.pinned[0].title.as_str()),
            (PullRequestState::Merged, "Renamed")
        );
        assert_eq!(lists.pinned[1], pull_request(2));
        assert_eq!(lists.pinned[2], pull_request(3));
        assert!(!lists.is_pin_placeholder(3));
        assert!(!lists.reconcile_pinned());
    }

    /// A read takes an unlisted pin (a placeholder too) in, but never
    /// undoes a merge, nor a close unless it is newer; a listed or
    /// unpinned one is left alone.
    #[test]
    fn a_read_never_undoes_a_finish_known_here() {
        let mut lists = QueueLists::default();
        lists.restore_pinned(
            &[1, 2, 3, 4].map(|id| PinnedPullRequest {
                id,
                repo: RepoRef {
                    owner: "octo".into(),
                    name: "widgets".into(),
                },
                number: id,
            }),
            |pin| (pin.id != 4).then(|| pull_request(pin.id)),
        );
        lists.pinned[0].state = PullRequestState::Merged;
        lists.pinned[0].updated_at = "t5".into();
        lists.pinned[1].state = PullRequestState::Closed;
        lists.pinned[1].updated_at = "t5".into();
        lists.authored.push(pull_request(3));

        // Answers asked before the finishes (open, t4), and a reopen after the close (t6).
        let mut lagging = pull_request(1);
        lagging.updated_at = "t4".into();
        lagging.title = "Renamed".into();
        assert!(lists.take_pinned_read(&lagging));
        assert_eq!(
            (lists.pinned[0].state, lists.pinned[0].updated_at.as_str()),
            (PullRequestState::Merged, "t5")
        );
        assert_eq!(lists.pinned[0].title, "Renamed");
        let mut stale = pull_request(2);
        stale.updated_at = "t4".into();
        assert!(!lists.take_pinned_read(&stale));
        assert_eq!(lists.pinned[1].state, PullRequestState::Closed);
        let mut reopened = pull_request(2);
        reopened.updated_at = "t6".into();
        assert!(lists.take_pinned_read(&reopened));
        assert_eq!(lists.pinned[1].state, PullRequestState::Open);

        // Listed, unpinned: nothing; the placeholder is read into place.
        let mut listed = pull_request(3);
        listed.title = "Elsewhere".into();
        assert!(!lists.take_pinned_read(&listed));
        assert!(!lists.take_pinned_read(&pull_request(9)));
        assert!(lists.take_pinned_read(&pull_request(4)));
        assert!(!lists.is_pin_placeholder(4));
    }
}
