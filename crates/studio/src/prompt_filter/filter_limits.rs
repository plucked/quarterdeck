/// The most entries one mark or unmark call may carry.
pub const MAX_FILTER_BATCH: usize = 256;

/// The longest reason, in characters, after its whitespace is collapsed to
/// single spaces: one short sentence.
pub const MAX_REASON_CHARS: usize = 240;
