/// Where a pull request goes once its pin is taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterUnpin {
    /// A tab still shows it (Mine, To review, Others): nothing more.
    Shown,
    /// No tab shows it: first in the Opened group (the oldest opened drops
    /// past the cap of 20), as opening it by number would have put it, so
    /// it does not vanish once another row is selected.
    ToOpened,
    /// It was a pin not read yet (a placeholder): there is no pull request
    /// to keep, so it just goes.
    Gone,
}

impl AfterUnpin {
    /// Decides from whether the pin was a placeholder and whether a tab
    /// shows the pull request now that it is unpinned.
    pub fn decide(was_placeholder: bool, has_row: bool) -> Self {
        match (was_placeholder, has_row) {
            (true, _) => Self::Gone,
            (false, true) => Self::Shown,
            (false, false) => Self::ToOpened,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A placeholder just goes; a read one goes to Opened only when no tab shows it.
    #[test]
    fn opened_only_when_no_tab_shows_it() {
        assert_eq!(AfterUnpin::decide(true, false), AfterUnpin::Gone);
        assert_eq!(AfterUnpin::decide(true, true), AfterUnpin::Gone);
        assert_eq!(AfterUnpin::decide(false, true), AfterUnpin::Shown);
        assert_eq!(AfterUnpin::decide(false, false), AfterUnpin::ToOpened);
    }
}
