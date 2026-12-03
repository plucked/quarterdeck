use std::cmp::Ordering;

/// How many pull requests can be pinned at once; pinning one more is
/// refused (no older pin is dropped for it). It also bounds what a refresh
/// reads for the pins.
pub const MAX_PINNED: usize = 20;

/// What pinning or unpinning a pull request does (the row's pin button, or `p`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinToggle {
    /// It was not pinned: it is pinned, last in the Pinned tab.
    Pin,
    /// It was pinned: the pin goes.
    Unpin,
    /// It was not pinned and [`MAX_PINNED`] are: nothing changes, and the
    /// sidebar says to unpin one first.
    RefusedAtCap,
}

impl PinToggle {
    /// Decides from where the pull request stands among the pins
    /// (`position`, `None` when not pinned) and how many are pinned.
    pub fn decide(position: Option<usize>, pinned_count: usize) -> Self {
        match (position, pinned_count.cmp(&MAX_PINNED)) {
            (Some(_), _) => Self::Unpin,
            (None, Ordering::Less) => Self::Pin,
            (None, Ordering::Equal | Ordering::Greater) => Self::RefusedAtCap,
        }
    }

    /// What the sidebar's status line says after a refused pin.
    pub fn refusal_text() -> String {
        format!("{MAX_PINNED} pull requests are pinned: unpin one first")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pinned one unpins at any count; one not pinned pins below the
    /// cap and is refused at it.
    #[test]
    fn pins_below_the_cap_and_unpins_always() {
        assert_eq!(PinToggle::decide(Some(3), MAX_PINNED), PinToggle::Unpin);
        assert_eq!(PinToggle::decide(Some(0), 1), PinToggle::Unpin);
        assert_eq!(PinToggle::decide(None, 0), PinToggle::Pin);
        assert_eq!(PinToggle::decide(None, MAX_PINNED - 1), PinToggle::Pin);
        assert_eq!(PinToggle::decide(None, MAX_PINNED), PinToggle::RefusedAtCap);
    }
}
