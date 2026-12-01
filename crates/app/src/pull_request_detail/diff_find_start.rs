use super::diff_find_matches::DiffFindMatches;
use super::diff_find_place::DiffFindPlace;
use super::diff_find_reveal::DiffFindReveal;

/// Which match a finished Find search selects, and how far the diff goes
/// to show it: the one decision for every search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiffFindStart {
    /// The query changed: the first match at or after this place (the
    /// selected match, else the reader's place in the current file; none:
    /// the first match), then on through later files, wrapping to the top.
    /// The diff scrolls to it when its line has a row; a collapsed file
    /// stays folded.
    At(Option<DiffFindPlace>),
    /// The query stayed but the shown files, their diffs or the layout
    /// changed: the selected match again (the same line, by its number on
    /// its side, and offset), else the nearest following one that remains,
    /// else the first. The view stays where it is.
    Keep,
}

impl DiffFindStart {
    /// The occurrence of `found` to select, given the matches shown until
    /// now (`previous`, with `current` selected).
    pub fn select_in(
        self,
        found: &DiffFindMatches,
        previous: &DiffFindMatches,
        current: usize,
    ) -> usize {
        match self {
            Self::At(place) => found.first_at_or_after(place.as_ref()),
            Self::Keep => found.kept_selection(previous, current).unwrap_or(0),
        }
    }

    /// How far selecting the match goes to show it: typing never unfolds.
    pub fn reveal(self) -> DiffFindReveal {
        match self {
            Self::At(_) => DiffFindReveal::ScrollIfShown,
            Self::Keep => DiffFindReveal::Stay,
        }
    }
}
