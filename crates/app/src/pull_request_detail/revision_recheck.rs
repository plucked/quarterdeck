use super::changed_files::ChangedFiles;
use super::recheck_facts::RecheckFacts;
use super::review_target::ReviewTarget;

/// What the detail does when a queue refresh asks it to re-check the shown
/// pull request's commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionRecheck {
    /// Nothing to ask: no pull request shows; or it shows as a combined
    /// range, which follows its commits otherwise (a native stack's
    /// conditional stack request, and for a branch-matched stack the branch
    /// lookup the queue's own lists repeat every refresh; a branch-matched
    /// stack of others' pull requests gets its branch commits again only when
    /// the issues API reports a newer `updated_at`, so a combined review of
    /// one can miss a push until then); or its files failed to load, which
    /// showing it again retries; or GitHub answered 404 or 410 for it, so
    /// refreshes stop asking until another selection, a newer version of it
    /// or a later successful check (`RecheckStatus::Gone`).
    NotApplicable,
    /// A check of the shown commits is already on its way (a newer
    /// `updated_at` started it, or an earlier re-check).
    AlreadyAsking,
    /// The files are still loading, or a comment is being written: ask once
    /// that ends, so neither is replaced under the reader.
    Waiting,
    /// Ask GitHub now, conditionally.
    Now,
}

impl RevisionRecheck {
    /// Decides from what shows, how far its files are, and what is in flight.
    pub fn decide(facts: &RecheckFacts) -> Self {
        match (facts.target, facts.files) {
            (None | Some(ReviewTarget::Combined(_) | ReviewTarget::AwaitingStack), _)
            | (Some(ReviewTarget::Layer), None | Some(ChangedFiles::Failed(_))) => {
                Self::NotApplicable
            }
            (Some(ReviewTarget::Layer), Some(_)) if facts.is_gone => Self::NotApplicable,
            (Some(ReviewTarget::Layer), Some(ChangedFiles::Loading(_))) => Self::Waiting,
            (Some(ReviewTarget::Layer), Some(ChangedFiles::Loaded(_))) if facts.is_checking => {
                Self::AlreadyAsking
            }
            (Some(ReviewTarget::Layer), Some(ChangedFiles::Loaded(_))) if facts.is_editing => {
                Self::Waiting
            }
            (Some(ReviewTarget::Layer), Some(ChangedFiles::Loaded(_))) => Self::Now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pull_request_detail::load_progress::LoadProgress;

    /// Facts for a shown layer whose files are `files`, nothing in flight.
    fn layer(files: &ChangedFiles) -> RecheckFacts<'_> {
        RecheckFacts {
            target: Some(&ReviewTarget::Layer),
            files: Some(files),
            is_checking: false,
            is_editing: false,
            is_gone: false,
        }
    }

    /// A loaded layer asks now; a check in flight, a load or an open editor
    /// defers or skips it.
    #[test]
    fn a_loaded_layer_asks_unless_something_is_in_flight() {
        let loaded = ChangedFiles::Loaded(Vec::new());
        assert_eq!(
            RevisionRecheck::decide(&layer(&loaded)),
            RevisionRecheck::Now
        );
        let checking = RecheckFacts {
            is_checking: true,
            ..layer(&loaded)
        };
        assert_eq!(
            RevisionRecheck::decide(&checking),
            RevisionRecheck::AlreadyAsking
        );
        let editing = RecheckFacts {
            is_editing: true,
            ..layer(&loaded)
        };
        assert_eq!(RevisionRecheck::decide(&editing), RevisionRecheck::Waiting);
        let loading = ChangedFiles::Loading(LoadProgress::ReadingCache);
        assert_eq!(
            RevisionRecheck::decide(&layer(&loading)),
            RevisionRecheck::Waiting
        );
    }

    /// A pull request GitHub answered 404 or 410 for is not asked again,
    /// loaded or loading.
    #[test]
    fn a_gone_pull_request_is_not_asked_again() {
        let loaded = ChangedFiles::Loaded(Vec::new());
        let loading = ChangedFiles::Loading(LoadProgress::ReadingCache);
        for files in [&loaded, &loading] {
            let gone = RecheckFacts {
                is_gone: true,
                ..layer(files)
            };
            assert_eq!(
                RevisionRecheck::decide(&gone),
                RevisionRecheck::NotApplicable
            );
        }
    }

    /// Nothing shown, failed files and a combined range ask nothing.
    #[test]
    fn nothing_to_ask_without_a_loaded_layer() {
        let failed = ChangedFiles::Failed("offline".into());
        assert_eq!(
            RevisionRecheck::decide(&layer(&failed)),
            RevisionRecheck::NotApplicable
        );
        let nothing = RecheckFacts {
            target: None,
            files: None,
            ..layer(&failed)
        };
        assert_eq!(
            RevisionRecheck::decide(&nothing),
            RevisionRecheck::NotApplicable
        );
        let loaded = ChangedFiles::Loaded(Vec::new());
        let awaiting = RecheckFacts {
            target: Some(&ReviewTarget::AwaitingStack),
            ..layer(&loaded)
        };
        assert_eq!(
            RevisionRecheck::decide(&awaiting),
            RevisionRecheck::NotApplicable
        );
    }
}
