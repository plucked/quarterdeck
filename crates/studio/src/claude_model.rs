/// A Claude model the reviewer picks for a run, passed to Claude Code as
/// `--model <alias>`. The aliases always name the latest model of a family,
/// so a new release needs no app update.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ClaudeModel {
    /// The fastest and cheapest.
    Haiku,
    /// The balanced default.
    #[default]
    Sonnet,
    /// The most capable of the widely available models.
    Opus,
    /// The strongest at design and analysis, and the most expensive.
    Fable,
}

impl ClaudeModel {
    /// Every model, cheapest first, in the order a picker shows them.
    pub const ALL: [Self; 4] = [Self::Haiku, Self::Sonnet, Self::Opus, Self::Fable];

    /// The name a picker shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Haiku => "Haiku",
            Self::Sonnet => "Sonnet",
            Self::Opus => "Opus",
            Self::Fable => "Fable",
        }
    }

    /// Claude Code's alias for the latest model of this family.
    pub fn cli_alias(self) -> &'static str {
        match self {
            Self::Haiku => "haiku",
            Self::Sonnet => "sonnet",
            Self::Opus => "opus",
            Self::Fable => "fable",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model has its own label and lowercase CLI alias, and Sonnet is the default.
    #[test]
    fn labels_and_aliases_are_distinct() {
        let aliases: std::collections::HashSet<_> = ClaudeModel::ALL
            .iter()
            .map(|model| model.cli_alias())
            .collect();
        assert_eq!(aliases.len(), ClaudeModel::ALL.len());
        for model in ClaudeModel::ALL {
            assert_eq!(model.cli_alias(), model.label().to_lowercase());
        }
        assert_eq!(ClaudeModel::default(), ClaudeModel::Sonnet);
    }
}
