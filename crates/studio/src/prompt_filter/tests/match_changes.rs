use crate::prompt_filter::FilterStatus;

use super::fixtures::{draft, entry, paths};

/// Marking a matched path again replaces its reason; whitespace collapses to one line.
#[test]
fn marking_again_replaces_the_reason() {
    let mut draft = draft(&["a.rs", "b.rs"]);
    draft.mark(&[entry("b.rs", "First.")]);
    let response = draft.mark(&[
        entry("b.rs", "  Only\n renamed   locals. "),
        entry("a.rs", "Moved."),
    ]);
    assert_eq!(response.status, FilterStatus::Accepted);
    assert_eq!((response.matched, response.total_files), (2, 2));
    // Matches read in inventory order, not marking order.
    assert_eq!(
        draft.matches(0, 10).matches,
        [
            entry("a.rs", "Moved."),
            entry("b.rs", "Only renamed locals.")
        ]
    );
}

/// Unmarking removes matches; a candidate that was not matched is left as it is.
#[test]
fn unmarking_removes_matches() {
    let mut draft = draft(&["a.rs", "b.rs", "c.rs"]);
    draft.mark(&[entry("a.rs", "Moved."), entry("b.rs", "Formatting.")]);
    let response = draft.unmark(&paths(&["a.rs", "c.rs"]));
    assert_eq!(response.status, FilterStatus::Accepted);
    assert_eq!(response.matched, 1);
    assert_eq!(draft.matches(0, 10).matches, [entry("b.rs", "Formatting.")]);
}

/// Match pages follow `next_offset` through every match exactly once.
#[test]
fn match_pages_cover_every_match() {
    let names: Vec<String> = (0..600).map(|index| format!("src/{index:03}.rs")).collect();
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut draft = draft(&all);
    for chunk in all.chunks(200) {
        let entries: Vec<_> = chunk
            .iter()
            .map(|path| entry(path, "Formatting only."))
            .collect();
        assert_eq!(draft.mark(&entries).status, FilterStatus::Accepted);
    }
    let mut offset = 0;
    let mut seen = Vec::new();
    loop {
        let page = draft.matches(offset, 256);
        assert_eq!(page.total, 600);
        seen.extend(page.matches.into_iter().map(|found| found.path));
        let Some(next) = page.next_offset else { break };
        offset = next;
    }
    assert_eq!(seen, names);
}

/// The inventory pages candidate paths in their frozen order, without repeats.
#[test]
fn inventory_keeps_the_first_of_repeated_paths() {
    let draft = draft(&["b.rs", "a.rs", "b.rs"]);
    let page = draft.inventory(0, 10);
    assert_eq!(page.paths, ["b.rs", "a.rs"]);
    assert_eq!(page.total, 2);
}
