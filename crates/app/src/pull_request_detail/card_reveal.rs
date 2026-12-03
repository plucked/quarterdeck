use std::collections::HashMap;
use std::ops::Range;

use super::diff_line_ref::DiffLineRef;
use super::lines_to_reveal::lines_to_reveal;
use super::loaded_file::LoadedFile;
use super::placed_card::PlacedCard;

/// What Show in file does for a card whose lines the diff hides: the line
/// the card then sits under, and the lines to reveal (new-side numbers, end
/// excluded) for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardReveal {
    pub line: DiffLineRef,
    pub lines: Range<u32>,
}

impl CardReveal {
    /// What Show in file does for each of `cards`, by card index: `None`
    /// for a card without a line at the shown revision, or whose last line
    /// the diff does not hide ([`lines_to_reveal`]). `file_index` finds a
    /// path's file in `files`. Worked out with the comment layout and after
    /// a reveal, so drawing a card only reads it.
    pub fn of_cards(
        cards: &[PlacedCard],
        file_index: &HashMap<&str, usize>,
        files: &[LoadedFile],
    ) -> Vec<Option<Self>> {
        cards
            .iter()
            .map(|placed| {
                let (side, last) = placed.anchor?;
                let file = *file_index.get(placed.path.as_str())?;
                let first = placed.start_line.unwrap_or(last);
                let lines = lines_to_reveal(files.get(file)?, side, first, last)?;
                Some(Self {
                    line: DiffLineRef {
                        file,
                        side,
                        line: last,
                    },
                    lines,
                })
            })
            .collect()
    }
}
