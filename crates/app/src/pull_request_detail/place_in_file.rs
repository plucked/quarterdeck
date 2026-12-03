use super::detail_row::DetailRow;
use super::diff_find_order::DiffFindOrder;

/// Where the reader is inside one file, for picking the first Find match at
/// or after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlaceInFile {
    /// Above the file's lines (its header, a note, a card under the header).
    Start,
    /// At a row of its lines, or at a hunk's header.
    At(DiffFindOrder),
    /// Below its lines (the bar over hidden lines, the card's end).
    End,
}

impl PlaceInFile {
    /// The place row `offset` of a file's rows `rows` shows: a line's or a
    /// hunk header's own, the nearest line above a comment card or composer,
    /// the start above the lines and the end below them.
    pub fn of_row(rows: &[DetailRow], offset: usize) -> Self {
        let Some(above) = rows.get(..=offset) else {
            return Self::Start;
        };
        for row in above.iter().rev() {
            match *row {
                DetailRow::UnifiedLine { hunk, line, .. } => {
                    return Self::At(DiffFindOrder::row_start(hunk, line));
                }
                DetailRow::SplitLine { hunk, row, .. } => {
                    let first_line = row.old.or(row.new).unwrap_or(0);
                    return Self::At(DiffFindOrder::row_start(hunk, first_line));
                }
                DetailRow::HunkHeader { hunk, .. } => {
                    return Self::At(DiffFindOrder::row_start(hunk, 0));
                }
                DetailRow::EndGap { .. } | DetailRow::FileEnd { .. } => return Self::End,
                // A card belongs to the line above it.
                DetailRow::CommentCard { .. } | DetailRow::Composer { .. } => {}
                DetailRow::NoSelection
                | DetailRow::FilesLoading
                | DetailRow::FilesFailed
                | DetailRow::SummaryBar
                | DetailRow::AllFilesHidden
                | DetailRow::FileHeader { .. }
                | DetailRow::FileNote { .. } => return Self::Start,
            }
        }
        Self::Start
    }

    /// Whether an occurrence at `order` in the same file lies before this place.
    pub fn is_after(self, order: DiffFindOrder) -> bool {
        match self {
            Self::Start => false,
            Self::At(place) => order < place,
            Self::End => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use qd_diff::SplitRow;

    use super::*;

    /// A line row is its own place, a card takes its line's, and the rows
    /// around the lines are the file's start and end.
    #[test]
    fn places_rows_of_a_file() {
        let rows = [
            DetailRow::FileHeader { file: 0 },
            DetailRow::HunkHeader { file: 0, hunk: 1 },
            DetailRow::SplitLine {
                file: 0,
                hunk: 1,
                row: SplitRow {
                    old: None,
                    new: Some(4),
                },
            },
            DetailRow::CommentCard {
                file: 0,
                card: 0,
                place: crate::pull_request_detail::card_place::CardPlace::OnLine,
            },
            DetailRow::FileEnd { file: 0 },
        ];
        assert_eq!(PlaceInFile::of_row(&rows, 0), PlaceInFile::Start);
        assert_eq!(
            PlaceInFile::of_row(&rows, 1),
            PlaceInFile::At(DiffFindOrder::row_start(1, 0))
        );
        assert_eq!(
            PlaceInFile::of_row(&rows, 3),
            PlaceInFile::At(DiffFindOrder::row_start(1, 4))
        );
        assert_eq!(PlaceInFile::of_row(&rows, 4), PlaceInFile::End);
        assert_eq!(PlaceInFile::of_row(&rows, 9), PlaceInFile::Start);
    }
}
