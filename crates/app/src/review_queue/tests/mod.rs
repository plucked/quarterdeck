//! Scenario tests of the review queue in a window, offline, from an isolated cache.
//!
//! Files:
//! - `queue_window.rs`: the queue in a test window over an isolated cache, and what the scenarios read back.
//! - `queue_search.rs`: the search field: narrowing, counts, cmd-k, Escape, Return, "Open …" rows and the Opened group.
//! - `pinned_pull_requests.rs`: the pins: a row's pin and `p`, the Pinned tab (cmd-4), unpinning, the Opened group, refreshes, merges, the selection, restore, placeholders, the cap.

mod pinned_pull_requests;
mod queue_search;
mod queue_window;
