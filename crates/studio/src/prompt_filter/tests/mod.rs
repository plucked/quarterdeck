//! Contract scenarios for prompt filter drafts.
//!
//! Files:
//! - `mark_validation.rs`: each rejection code and all-or-nothing calls.
//! - `match_changes.rs`: reason replacement, unmarking and match pages.
//! - `finished_receipt.rs`: content-bound receipts, sealing and receipt-bound output.
//! - `fixtures.rs`: small drafts and matches used across scenarios.

mod finished_receipt;
mod fixtures;
mod mark_validation;
mod match_changes;
