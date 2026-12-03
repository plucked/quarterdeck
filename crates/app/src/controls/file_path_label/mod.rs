//! `FilePathLabel`: a file path on one line that keeps the file name when
//! cropped, shortening the directory from its start.
//!
//! Files:
//! - `file_path_label.rs`: `FilePathLabel`, the component (old path of a rename, directory, name).
//! - `lead_text.rs`: `LeadText`, the text before the name, shaped and painted as far as it fits.
//! - `path_lead_fit.rs`: `PathLeadFit`, what of the text before the name fits in the room left.
//! - `one_line_text.rs`: `one_line_text`, a path part with control characters shown as spaces.
//! - `rename_prefix.rs`: `rename_prefix`, the old path (or only its directory, for a move) before a renamed file's path.
//! - `segment_fit.rs`: `SegmentFit`, how one part of that text shows (whole, its end, hidden).
//! - `measured_segment.rs`: `MeasuredSegment` and `TextCut`, a part's width and where it may be cut.

mod file_path_label;
mod lead_text;
mod measured_segment;
mod one_line_text;
mod path_lead_fit;
mod rename_prefix;
mod segment_fit;

pub use file_path_label::FilePathLabel;
pub(super) use one_line_text::one_line_text;
