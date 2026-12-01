use crate::prompt_filter::{FilterIssueCode, FilterStatus, PromptFilterDraft};

use super::fixtures::{draft, entry, paths};

/// The receipt of a finished draft with these matches over these paths.
fn receipt_of(draft: &mut PromptFilterDraft) -> String {
    draft.finish().receipt.unwrap().as_str().to_owned()
}

/// The receipt changes with the run, the snapshot, the paths, the matches and their reasons.
#[test]
fn receipt_binds_the_content() {
    // Set up: a baseline and one variant per bound field.
    let baseline = {
        let mut draft = draft(&["a.rs", "b.rs"]);
        draft.mark(&[entry("a.rs", "Moved.")]);
        receipt_of(&mut draft)
    };
    let mut other_run =
        PromptFilterDraft::new("run-2".into(), "snapshot".into(), paths(&["a.rs", "b.rs"]));
    other_run.mark(&[entry("a.rs", "Moved.")]);
    let mut other_snapshot =
        PromptFilterDraft::new("run".into(), "snapshot-2".into(), paths(&["a.rs", "b.rs"]));
    other_snapshot.mark(&[entry("a.rs", "Moved.")]);
    let mut other_paths = draft(&["a.rs", "c.rs"]);
    other_paths.mark(&[entry("a.rs", "Moved.")]);
    let mut other_match = draft(&["a.rs", "b.rs"]);
    other_match.mark(&[entry("b.rs", "Moved.")]);
    let mut other_reason = draft(&["a.rs", "b.rs"]);
    other_reason.mark(&[entry("a.rs", "Renamed.")]);

    // Expect: the versioned prefix, and a different digest for every variant.
    assert!(baseline.starts_with("prompt-filter-v1:"));
    assert_eq!(baseline.len(), "prompt-filter-v1:".len() + 64);
    for mut variant in [
        other_run,
        other_snapshot,
        other_paths,
        other_match,
        other_reason,
    ] {
        assert_ne!(receipt_of(&mut variant), baseline);
    }
}

/// Finishing seals the draft: later mutations are rejected and a retry returns the same receipt.
#[test]
fn finishing_freezes_the_matches() {
    let mut draft = draft(&["a.rs", "b.rs"]);
    draft.mark(&[entry("a.rs", "Moved.")]);
    let finished = draft.finish();
    assert_eq!(finished.status, FilterStatus::Finished);
    assert_eq!(draft.finish(), finished);

    let marked = draft.mark(&[entry("b.rs", "Formatting.")]);
    let unmarked = draft.unmark(&paths(&["a.rs"]));
    for response in [marked, unmarked] {
        assert_eq!(response.status, FilterStatus::Rejected);
        assert_eq!(response.issues[0].code, FilterIssueCode::AlreadyFinished);
    }
    let receipt = finished.receipt.unwrap();
    assert_eq!(
        draft.finished_matches(receipt.as_str()).unwrap(),
        [entry("a.rs", "Moved.")]
    );
}

/// Zero matches is a valid finished result.
#[test]
fn zero_matches_finish() {
    let mut draft = draft(&["a.rs"]);
    let receipt = receipt_of(&mut draft);
    assert_eq!(draft.finished_matches(&receipt).unwrap(), []);
}

/// The finished matches are handed out only for the exact receipt, and only once finished.
#[test]
fn a_wrong_receipt_is_refused() {
    let mut draft = draft(&["a.rs"]);
    draft.mark(&[entry("a.rs", "Moved.")]);
    assert!(draft.finished_matches("prompt-filter-v1:invented").is_err());
    let receipt = receipt_of(&mut draft);
    assert!(draft.finished_matches("prompt-filter-v1:invented").is_err());
    assert!(
        draft
            .finished_matches(&receipt[..receipt.len() - 1])
            .is_err()
    );
    assert!(draft.finished_matches(&receipt).is_ok());
}
