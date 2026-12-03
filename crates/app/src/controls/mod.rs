//! Small reusable pieces of UI drawn the same way wherever they show, and the
//! handler helper the option controls share.
//!
//! Files:
//! - `animated_reveal.rs`: `AnimatedReveal`, an interruptible expanding row with Reduce Motion support.
//! - `button.rs`: `Button`, a small text button.
//! - `number_flow/`: `NumberFlow`, formatted labels whose digits roll when values change.
//! - `progress_bar.rs`: `ProgressBar`, a smoothly changing progress fill.
//! - `value_motion.rs`: shared numeric animation timing and Reduce Motion preference.
//! - `checkbox.rs`: `Checkbox`, a drawn checkbox (checked, unchecked or mixed).
//! - `segmented_control.rs`: `SegmentedControl`, a row of exclusive options.
//! - `view_option.rs`: `view_option`, an option's select handler passing its value to the view.
//! - `fold_chevron.rs`: `FoldChevron`, the button folding a group.
//! - `file_path_label/`: `FilePathLabel`, a file path on one line that keeps the file name when cropped.
//! - `start_cropped_text.rs`: `StartCroppedText`, one line of text that keeps its end when cropped (`…dgets`).
//! - `icon_button.rs`: `IconButton` + `IconButtonTone`, a small square button holding one icon, with a tooltip.
//! - `hover_expand.rs`: `HoverExpand`, inline text that reveals its full width when hovered.
//! - `resize_handle.rs`: `ResizeHandle`, a divider dragged to resize the panel beside it.
//! - `text_tooltip.rs`: `TextTooltip`, a short text shown over an element on hover.
//! - `section_label.rs`: `SectionLabel`, the small uppercase subtle label heading a section.
//! - `pulsing_status.rs`: `PulsingStatus`, an accent status that pulses while it lasts, and the shared dot pulse.
//! - `repo_monogram.rs`: `RepoMonogram`, a repository's colored letter (sidebar, settings).
//! - `pill.rs`: `Pill` + `PillStyle`, a short label on a fully rounded shape (badges, counts, status).

mod animated_reveal;
mod button;
mod checkbox;
mod file_path_label;
mod fold_chevron;
mod hover_expand;
mod icon_button;
mod number_flow;
mod pill;
mod progress_bar;
mod pulsing_status;
mod repo_monogram;
mod resize_handle;
mod section_label;
mod segmented_control;
mod start_cropped_text;
mod text_tooltip;
mod value_motion;
mod view_option;

pub use animated_reveal::AnimatedReveal;
pub(crate) use animated_reveal::RevealMotion;
pub use button::Button;
pub use checkbox::{CheckState, Checkbox};
pub use file_path_label::FilePathLabel;
pub use fold_chevron::{FOLD_CHEVRON_SIZE, FoldChevron, FoldState};
pub use hover_expand::HoverExpand;
pub use icon_button::{IconButton, IconButtonTone};
pub use number_flow::NumberFlow;
pub use pill::{Pill, PillStyle};
pub use progress_bar::ProgressBar;
pub use pulsing_status::{PulsingStatus, dot_pulse};
pub use repo_monogram::RepoMonogram;
pub use resize_handle::{ResizeEdge, ResizeHandle};
pub use section_label::SectionLabel;
pub use segmented_control::SegmentedControl;
pub use start_cropped_text::StartCroppedText;
pub use text_tooltip::TextTooltip;
pub use view_option::view_option;
