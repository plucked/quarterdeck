//! `SegmentFit`: how much of one part of a path's lead shows.

/// How one segment before the file name shows in the room it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentFit {
    /// All of it.
    Whole,
    /// An ellipsis, then the text from this byte index on (always a `/`).
    EndFrom(usize),
    /// Nothing: there is no room, or nothing to show.
    Hidden,
}
