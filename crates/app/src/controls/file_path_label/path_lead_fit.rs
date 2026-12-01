//! `PathLeadFit`: what the text before a file name shows in the width left
//! beside the name.

use gpui::Pixels;

use super::measured_segment::MeasuredSegment;
use super::segment_fit::SegmentFit;

/// What a file path label shows before the file name: a rename's old path
/// (the prefix, `old/path.rs → `) and the directory. The name itself is
/// never part of the decision: the label's layout gives it its whole width
/// first, and this fit gets the room left beside it. The prefix gives way
/// before the directory; each is shortened from its start, behind an
/// ellipsis, at a `/`, so the folders nearest the file stay readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathLeadFit {
    prefix: SegmentFit,
    directory: SegmentFit,
}

impl PathLeadFit {
    /// Decides the fit of `prefix` (when the file was renamed) and
    /// `directory` in `available` pixels, an ellipsis being `ellipsis` wide.
    pub fn decide(
        prefix: Option<&MeasuredSegment>,
        directory: &MeasuredSegment,
        ellipsis: Pixels,
        available: Pixels,
    ) -> Self {
        // Everything fits: show it all.
        let prefix_width = prefix.map_or(Pixels::ZERO, MeasuredSegment::width);
        if prefix_width + directory.width() <= available {
            return Self {
                prefix: prefix.map_or(SegmentFit::Hidden, |_| SegmentFit::Whole),
                directory: SegmentFit::Whole,
            };
        }

        // The old path gives way first: its end, arrow included, while the
        // whole directory still fits after it.
        let shortened_prefix = prefix
            .and_then(|prefix| prefix.longest_end_within(ellipsis, available - directory.width()));
        if let Some(start) = shortened_prefix {
            return Self {
                prefix: SegmentFit::EndFrom(start),
                directory: SegmentFit::Whole,
            };
        }

        // Without the old path: the whole directory, else its longest end,
        // else nothing.
        Self {
            prefix: SegmentFit::Hidden,
            directory: Self::directory_alone(directory, ellipsis, available),
        }
    }

    /// How the rename's old path shows.
    pub fn prefix(self) -> SegmentFit {
        self.prefix
    }

    /// How the directory shows.
    pub fn directory(self) -> SegmentFit {
        self.directory
    }

    /// The directory's fit once the old path is hidden.
    fn directory_alone(
        directory: &MeasuredSegment,
        ellipsis: Pixels,
        available: Pixels,
    ) -> SegmentFit {
        if directory.width() <= available {
            return SegmentFit::Whole;
        }
        directory
            .longest_end_within(ellipsis, available)
            .map_or(SegmentFit::Hidden, SegmentFit::EndFrom)
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::super::measured_segment::TextCut;
    use super::*;

    const ELLIPSIS: f32 = 10.;

    /// `src/widgets/gadgets/` at 10 px per character: cuts at each `/`.
    fn directory() -> MeasuredSegment {
        MeasuredSegment::new(
            px(200.),
            vec![
                TextCut::new(3, px(30.)),
                TextCut::new(11, px(110.)),
                TextCut::new(19, px(190.)),
            ],
        )
    }

    /// `old/gadget.rs → ` at 10 px per character: one cut at its `/`.
    fn prefix() -> MeasuredSegment {
        MeasuredSegment::new(px(160.), vec![TextCut::new(3, px(30.))])
    }

    /// The fit of the test directory, after `prefix`, in `available` pixels.
    fn fit(prefix: Option<&MeasuredSegment>, available: f32) -> PathLeadFit {
        PathLeadFit::decide(prefix, &directory(), px(ELLIPSIS), px(available))
    }

    /// With room for everything, the whole directory shows.
    #[test]
    fn everything_fits() {
        let fit = fit(None, 200.);
        assert_eq!(fit.prefix(), SegmentFit::Hidden);
        assert_eq!(fit.directory(), SegmentFit::Whole);
    }

    /// A tight row keeps the directory's longest end that fits behind the ellipsis.
    #[test]
    fn directory_is_shortened_from_its_start_at_a_slash() {
        // `…` + `/gadgets/` (10 + 90) fits; `…` + `/widgets/gadgets/` (10 + 170) does not.
        assert_eq!(fit(None, 100.).directory(), SegmentFit::EndFrom(11));
        // `…/` is the least the directory shows.
        assert_eq!(fit(None, 20.).directory(), SegmentFit::EndFrom(19));
    }

    /// Without room even for `…/`, the directory disappears.
    #[test]
    fn directory_is_dropped_without_room_for_its_last_slash() {
        assert_eq!(fit(None, 19.).directory(), SegmentFit::Hidden);
    }

    /// A name as wide as the row leaves no room: nothing before it shows.
    #[test]
    fn name_wider_than_the_row_hides_everything_before_it() {
        let fit = fit(Some(&prefix()), 0.);
        assert_eq!(fit.prefix(), SegmentFit::Hidden);
        assert_eq!(fit.directory(), SegmentFit::Hidden);
    }

    /// The rename's old path gives way before the directory, shortened from its start first.
    #[test]
    fn rename_prefix_gives_way_before_the_directory() {
        // Room for both.
        let whole = fit(Some(&prefix()), 360.);
        assert_eq!(whole.prefix(), SegmentFit::Whole);
        assert_eq!(whole.directory(), SegmentFit::Whole);

        // `…/gadget.rs → ` (10 + 130) beside the whole directory (200).
        let shortened = fit(Some(&prefix()), 340.);
        assert_eq!(shortened.prefix(), SegmentFit::EndFrom(3));
        assert_eq!(shortened.directory(), SegmentFit::Whole);

        // No room for the old path's end: it goes, the directory stays whole.
        let dropped = fit(Some(&prefix()), 339.);
        assert_eq!(dropped.prefix(), SegmentFit::Hidden);
        assert_eq!(dropped.directory(), SegmentFit::Whole);

        // Tighter still: the directory is shortened as without a rename.
        let tight = fit(Some(&prefix()), 100.);
        assert_eq!(tight.prefix(), SegmentFit::Hidden);
        assert_eq!(tight.directory(), SegmentFit::EndFrom(11));
    }
}
