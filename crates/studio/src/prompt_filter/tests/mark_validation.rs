use crate::prompt_filter::{FilterIssueCode, FilterStatus, MAX_FILTER_BATCH, MAX_REASON_CHARS};

use super::fixtures::{draft, entry, paths};

/// Each problem of a mark call has its own code and points at its entry.
#[test]
fn each_problem_has_its_code() {
    let mut draft = draft(&["a.rs", "b.rs"]);
    let response = draft.mark(&[
        entry("missing.rs", "Renamed only."),
        entry("a.rs", "Renamed only."),
        entry("a.rs", "Again."),
        entry("b.rs", "   \n "),
    ]);
    assert_eq!(response.status, FilterStatus::Rejected);
    let codes: Vec<_> = response
        .issues
        .iter()
        .map(|issue| (issue.code, issue.index))
        .collect();
    assert_eq!(
        codes,
        [
            (FilterIssueCode::UnknownPath, Some(0)),
            (FilterIssueCode::DuplicatePath, Some(2)),
            (FilterIssueCode::EmptyReason, Some(3)),
        ]
    );
    assert_eq!(response.issue_count, 3);

    // A reason one character over the limit is too long; at the limit it is accepted.
    let too_long = "x".repeat(MAX_REASON_CHARS + 1);
    let response = draft.mark(&[entry("a.rs", &too_long)]);
    assert_eq!(response.issues[0].code, FilterIssueCode::ReasonTooLong);
    let at_limit = "é".repeat(MAX_REASON_CHARS);
    assert_eq!(
        draft.mark(&[entry("a.rs", &at_limit)]).status,
        FilterStatus::Accepted
    );
}

/// Empty and oversized batches are rejected as a whole before their entries are read.
#[test]
fn batch_size_is_bounded() {
    let mut draft = draft(&["a.rs"]);
    assert_eq!(draft.mark(&[]).issues[0].code, FilterIssueCode::EmptyBatch);
    assert_eq!(
        draft.unmark(&[]).issues[0].code,
        FilterIssueCode::EmptyBatch
    );
    let oversized = vec![entry("a.rs", "Formatting only."); MAX_FILTER_BATCH + 1];
    let response = draft.mark(&oversized);
    assert_eq!(response.issues.len(), 1);
    assert_eq!(response.issues[0].code, FilterIssueCode::TooManyEntries);
    assert_eq!(
        draft
            .unmark(&vec!["a.rs".to_owned(); MAX_FILTER_BATCH + 1])
            .issues[0]
            .code,
        FilterIssueCode::TooManyEntries
    );
}

/// A rejected call changes nothing, even when most of its entries were valid.
#[test]
fn a_rejected_call_changes_nothing() {
    let mut draft = draft(&["a.rs", "b.rs", "c.rs"]);
    draft.mark(&[entry("a.rs", "Imports reordered.")]);

    // Set up: one bad entry among good ones, in a mark and in an unmark.
    let marked = draft.mark(&[
        entry("b.rs", "Formatting only."),
        entry("a.rs", "A new reason."),
        entry("nope.rs", "Unknown."),
    ]);
    let unmarked = draft.unmark(&paths(&["a.rs", "nope.rs"]));

    // Expect: both rejected, the first match and its reason untouched.
    assert_eq!(marked.status, FilterStatus::Rejected);
    assert_eq!(unmarked.status, FilterStatus::Rejected);
    assert_eq!(unmarked.issues[0].code, FilterIssueCode::UnknownPath);
    let page = draft.matches(0, 10);
    assert_eq!(page.matches, [entry("a.rs", "Imports reordered.")]);
}

/// An unknown path's echo is cut, while the index still names the entry.
#[test]
fn echoed_unknown_paths_are_bounded() {
    let mut draft = draft(&["a.rs"]);
    let long_path = "x".repeat(10_000);
    let response = draft.mark(&[entry(&long_path, "Moved.")]);
    let issue = &response.issues[0];
    assert_eq!(issue.index, Some(0));
    assert!(issue.path.as_ref().unwrap().chars().count() <= 512);
}
