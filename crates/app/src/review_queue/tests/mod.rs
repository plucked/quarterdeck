//! Scenario tests of the review queue in a window, offline, from an isolated cache.
//!
//! Files:
//! - `queue_window.rs`: the queue in a test window over an isolated cache, and what the scenarios read back.
//! - `queue_search.rs`: the search field: narrowing, counts, cmd-k, Escape, Return, "Open …" rows and the Opened group.

mod queue_search;
mod queue_window;
