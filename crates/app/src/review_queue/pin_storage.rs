/// Whether the queue may change and save the pins this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinStorage {
    /// The saved pins were read (or there were none): pins change and are
    /// saved.
    Writable,
    /// The saved pins could not be read at launch: pinning is off for the
    /// session (the pin buttons and `p` say so) and the saved pins are
    /// never written, since writing replaces them all and would lose the
    /// ones a later launch may read again.
    SavedPinsUnreadable,
}

impl PinStorage {
    /// What the sidebar's status line says when a pin or unpin is refused
    /// because the saved pins could not be read.
    pub fn refusal_text() -> &'static str {
        "The saved pins could not be read: pinning is off until the next launch"
    }
}
