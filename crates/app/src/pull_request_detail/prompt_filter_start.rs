use super::instruction_check::InstructionCheck;

/// What a click on Filter (or ⌘↩ in its field) does: start a run, or which
/// reason keeps it from starting. Decided once from the facts at the click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PromptFilterStart {
    Start,
    /// A run is in flight; a second one never starts beside it.
    AlreadyRunning,
    /// The shown review has no loaded files yet.
    NoFilesLoaded,
    EmptyInstruction,
    InstructionTooLong,
    /// Every loaded file is viewed, so there is nothing to judge.
    EveryFileViewed,
}

/// What `PromptFilterStart::decide` looks at.
#[derive(Debug, Clone, Copy)]
pub(super) struct PromptFilterStartFacts {
    pub is_running: bool,
    pub loaded_files: usize,
    pub instruction: InstructionCheck,
    pub candidates: usize,
}

impl PromptFilterStart {
    /// Starts only with no run in flight, loaded files, an instruction that
    /// fits and at least one unviewed file, checked in that order.
    pub fn decide(facts: PromptFilterStartFacts) -> Self {
        match (
            facts.is_running,
            facts.loaded_files,
            facts.instruction,
            facts.candidates,
        ) {
            (true, _, _, _) => Self::AlreadyRunning,
            (false, 0, _, _) => Self::NoFilesLoaded,
            (false, _, InstructionCheck::Empty, _) => Self::EmptyInstruction,
            (false, _, InstructionCheck::TooLong { .. }, _) => Self::InstructionTooLong,
            (false, _, InstructionCheck::Fits, 0) => Self::EveryFileViewed,
            (false, _, InstructionCheck::Fits, _) => Self::Start,
        }
    }

    /// The hint under a disabled Filter button: only for every file
    /// viewed, worked out from the current marks so it goes as soon as a
    /// file is unmarked; the other reasons already show (the too-long line,
    /// the run's progress) or need none.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Self::EveryFileViewed => Some("Every file is already viewed."),
            Self::Start
            | Self::AlreadyRunning
            | Self::NoFilesLoaded
            | Self::EmptyInstruction
            | Self::InstructionTooLong => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The facts of a click that starts a run.
    fn startable() -> PromptFilterStartFacts {
        PromptFilterStartFacts {
            is_running: false,
            loaded_files: 3,
            instruction: InstructionCheck::Fits,
            candidates: 2,
        }
    }

    /// A run starts only with no run in flight, files, a fitting instruction and an unviewed file.
    #[test]
    fn starts_only_when_everything_is_in_place() {
        assert_eq!(
            PromptFilterStart::decide(startable()),
            PromptFilterStart::Start
        );
        let cases = [
            (
                PromptFilterStartFacts {
                    is_running: true,
                    ..startable()
                },
                PromptFilterStart::AlreadyRunning,
            ),
            (
                PromptFilterStartFacts {
                    loaded_files: 0,
                    candidates: 0,
                    ..startable()
                },
                PromptFilterStart::NoFilesLoaded,
            ),
            (
                PromptFilterStartFacts {
                    instruction: InstructionCheck::Empty,
                    ..startable()
                },
                PromptFilterStart::EmptyInstruction,
            ),
            (
                PromptFilterStartFacts {
                    instruction: InstructionCheck::TooLong { chars: 2001 },
                    ..startable()
                },
                PromptFilterStart::InstructionTooLong,
            ),
            (
                PromptFilterStartFacts {
                    candidates: 0,
                    ..startable()
                },
                PromptFilterStart::EveryFileViewed,
            ),
        ];
        for (facts, expected) in cases {
            assert_eq!(PromptFilterStart::decide(facts), expected, "{facts:?}");
        }
        assert_eq!(
            PromptFilterStart::EveryFileViewed.hint(),
            Some("Every file is already viewed.")
        );
        assert_eq!(PromptFilterStart::EmptyInstruction.hint(), None);
    }
}
