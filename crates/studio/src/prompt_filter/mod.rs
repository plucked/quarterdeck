//! A private prompt filter draft over one run's frozen candidate paths: the
//! agent marks the files whose change satisfies the reviewer's instruction,
//! each with a one-line reason, and finishes with a content-bound receipt.
//! Every call is validated whole and applied whole or not at all. This
//! module reads no diffs and has no process, runtime, transport or storage work.
//!
//! Files:
//! - `prompt_filter_draft.rs`: `PromptFilterDraft`, the frozen inventory, the matches and sealing.
//! - `prompt_filter_match.rs`: `PromptFilterMatch`, a matched path and its reason.
//! - `filter_limits.rs`: the batch size and reason length limits.
//! - `filter_issue.rs`, `filter_issue_code.rs`: why a call was rejected, for repair.
//! - `filter_response.rs`, `filter_status.rs`: what a mark, unmark or finish call did.
//! - `match_page.rs`: `MatchPage`, a bounded page of the current matches.
//! - `filter_receipt.rs`: `FilterReceipt`, the `prompt-filter-v1:<sha256>` proof of a finished filter.
//! - `tests/`: validation, atomicity and receipt scenarios.

mod filter_issue;
mod filter_issue_code;
mod filter_limits;
mod filter_receipt;
mod filter_response;
mod filter_status;
mod match_page;
mod prompt_filter_draft;
mod prompt_filter_match;

pub use filter_issue::FilterIssue;
pub use filter_issue_code::FilterIssueCode;
pub use filter_limits::{MAX_FILTER_BATCH, MAX_REASON_CHARS};
pub use filter_receipt::FilterReceipt;
pub use filter_response::FilterResponse;
pub use filter_status::FilterStatus;
pub use match_page::MatchPage;
pub use prompt_filter_draft::PromptFilterDraft;
pub use prompt_filter_match::PromptFilterMatch;

#[cfg(test)]
mod tests;
