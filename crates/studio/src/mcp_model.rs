use crate::ClaudeModel;

/// Which Claude model an MCP run asks for: each artifact keeps its
/// established selection, and the prompt filter uses the reviewer's pick.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum McpModel {
    /// No `--model`: Claude Code's own default (Brief).
    ClaudeDefault,
    /// `--model opus --effort high` (Guided review).
    OpusHigh,
    /// `--model <alias>` and no `--effort`, so the model's default effort applies.
    Chosen(ClaudeModel),
}

impl McpModel {
    /// The command-line arguments that select this model.
    pub(crate) fn arguments(self) -> Vec<&'static str> {
        match self {
            Self::ClaudeDefault => Vec::new(),
            Self::OpusHigh => vec!["--model", "opus", "--effort", "high"],
            Self::Chosen(model) => vec!["--model", model.cli_alias()],
        }
    }
}
