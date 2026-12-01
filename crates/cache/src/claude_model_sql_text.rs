//! SQL text of `qd-studio`'s `ClaudeModel`, the prompt filter's model kept in
//! `review_layout`. It is mapped here, beside its store, because `qd-studio`
//! knows nothing of SQLite.

use qd_studio::ClaudeModel;

/// The stored value of a model; the column's CHECK constraint lists the same values.
pub(crate) fn claude_model_as_sql_text(model: ClaudeModel) -> &'static str {
    match model {
        ClaudeModel::Haiku => "haiku",
        ClaudeModel::Sonnet => "sonnet",
        ClaudeModel::Opus => "opus",
        ClaudeModel::Fable => "fable",
    }
}

/// Decodes a stored model; `None` for anything else.
pub(crate) fn claude_model_from_sql_text(text: &str) -> Option<ClaudeModel> {
    ClaudeModel::ALL
        .into_iter()
        .find(|model| claude_model_as_sql_text(*model) == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model decodes from the text it is stored as, and nothing else decodes.
    #[test]
    fn models_round_trip_through_sql_text() {
        for model in ClaudeModel::ALL {
            assert_eq!(
                claude_model_from_sql_text(claude_model_as_sql_text(model)),
                Some(model)
            );
        }
        assert_eq!(claude_model_from_sql_text("gpt"), None);
    }
}
