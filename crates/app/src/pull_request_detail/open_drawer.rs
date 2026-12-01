/// Which drawer opens under the Files header's search row: none, or the
/// Kind and Type filters. One at a time, so drawers never stack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum OpenDrawer {
    #[default]
    Closed,
    Filters,
}

impl OpenDrawer {
    /// What is open after `drawer`'s toggle is clicked: it closes when it
    /// is the open one, else it opens in place of any other.
    pub fn toggled(self, drawer: Self) -> Self {
        if self == drawer { Self::Closed } else { drawer }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A toggle opens its drawer, and closes it when it is already open.
    #[test]
    fn a_toggle_opens_and_closes_its_drawer() {
        assert_eq!(
            OpenDrawer::Closed.toggled(OpenDrawer::Filters),
            OpenDrawer::Filters
        );
        assert_eq!(
            OpenDrawer::Filters.toggled(OpenDrawer::Filters),
            OpenDrawer::Closed
        );
    }
}
