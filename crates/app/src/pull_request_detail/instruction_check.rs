use std::cmp::Ordering;

use qd_studio::MAX_FILTER_INSTRUCTION_CHARS;

/// Whether the reviewer's prompt filter instruction can be sent: empty
/// (nothing to run), within `MAX_FILTER_INSTRUCTION_CHARS` once trimmed, or
/// too long. A long one is refused with its length rather than cut, so the
/// run never judges by an instruction the reviewer did not write. Worked
/// out when the text changes, never while drawing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum InstructionCheck {
    #[default]
    Empty,
    Fits,
    TooLong {
        chars: usize,
    },
}

impl InstructionCheck {
    /// Checks `text` as the instruction field holds it.
    pub fn of(text: &str) -> Self {
        let instruction = text.trim();
        if instruction.is_empty() {
            return Self::Empty;
        }
        let chars = instruction.chars().count();
        match chars.cmp(&MAX_FILTER_INSTRUCTION_CHARS) {
            Ordering::Less | Ordering::Equal => Self::Fits,
            Ordering::Greater => Self::TooLong { chars },
        }
    }

    /// The line shown under the field for an instruction that is too long.
    pub fn error(self) -> Option<String> {
        match self {
            Self::Empty | Self::Fits => None,
            Self::TooLong { chars } => Some(format!(
                "The instruction is {chars} characters; shorten it to {MAX_FILTER_INSTRUCTION_CHARS}."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blank text is empty, text up to the limit fits, and longer text is refused with its length.
    #[test]
    fn instructions_are_empty_fitting_or_too_long() {
        assert_eq!(InstructionCheck::of("  \n "), InstructionCheck::Empty);
        assert_eq!(
            InstructionCheck::of("Hide pure renames"),
            InstructionCheck::Fits
        );
        // Whitespace around the instruction does not count.
        let at_limit = format!("  {}  ", "é".repeat(MAX_FILTER_INSTRUCTION_CHARS));
        assert_eq!(InstructionCheck::of(&at_limit), InstructionCheck::Fits);
        let too_long = "x".repeat(MAX_FILTER_INSTRUCTION_CHARS + 1);
        let check = InstructionCheck::of(&too_long);
        assert_eq!(
            check,
            InstructionCheck::TooLong {
                chars: MAX_FILTER_INSTRUCTION_CHARS + 1
            }
        );
        assert!(check.error().unwrap().contains("2001 characters"));
        assert_eq!(InstructionCheck::Fits.error(), None);
    }
}
