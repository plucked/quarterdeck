//! Keyboard, toolbar and mode-switch scenarios for a rendered review composer.
//! - `block_separation.rs` covers the blank lines block buttons add so no line is glued
//!   under a quote or list.
//! - `fenced_code.rs` covers native edits inside nested code and suggestions.
//! - `list_continuation.rs` covers Return and Shift-Return inside a list.
//! - `quote_continuation.rs` covers Return and Shift-Return inside a quote, and Return over rows.
//! - `rich_editing.rs` covers clipboard, links, selections and formatting across modes.

mod block_separation;
mod fenced_code;
mod list_continuation;
mod quote_continuation;
mod rich_editing;
