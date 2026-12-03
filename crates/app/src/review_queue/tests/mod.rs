//! Scenario tests of the review queue in a window, offline, from an isolated cache.
//!
//! Files:
//! - `queue_window.rs`: the queue in a test window over an isolated cache, and what the scenarios read back.
//! - `queue_search.rs`: the search field: narrowing, counts, cmd-k, Escape, Return, "Open …" rows and the Opened group.
//! - `row_references.rs`: what a row reads before its author: `name#12` in the flat lists (Opened, Pinned), owners when two share a name, `#12` under a header, a long name cropped with the number whole.
//! - `pinned_pull_requests.rs`: the pins: a row's pin and `p`, the Pinned tab (cmd-4), unpinning, the Opened group, refreshes, merges, the selection, restore, placeholders, the cap, saved pins that do not read, an unpinned one back in Opened.
//! - `pin_placeholders.rs`: pins not read yet (their cached row gone): never a "Show … in Pinned" target nor a selection, filled in by an open of their reference; a saved selection on one waiting for the read of the pins.
//! - `opened_reads.rs`: what a re-read of an opened pull request, or opening one by number, brings in: never undoing a merge or close done here, a newer reopen taken.
//! - `layer_reads.rs`: what opening a stack layer in no list brings in: never undoing a merge or close done here, even one finished while its fetch ran; a newer reopen taken.
//! - `pinned_reads.rs`: what the read of the pins after a refresh brings in: never undoing a merge or close done here; a throttle it meets moving the timed refresh; a pin GitHub does not find no longer read until cmd-r.

mod layer_reads;
mod opened_reads;
mod pin_placeholders;
mod pinned_pull_requests;
mod pinned_reads;
mod queue_search;
mod queue_window;
mod row_references;
