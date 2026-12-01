use std::borrow::Cow;
use std::fmt::Write as _;

/// A repository path as prompt text shows it: control characters (Git
/// allows a newline in a path) written as visible JSON-style escapes (`\n`,
/// `\r`, `\t`, else `\u001b`), so a path cannot start a line of its own and
/// fake a heading of the prompt. Every other character is kept; a path
/// without control characters is borrowed as it is. The escapes read the
/// same inside a JSON string, so an agent that copies the shown path into a
/// tool call's JSON names the exact path.
pub(crate) fn escaped_path(path: &str) -> Cow<'_, str> {
    if !has_control_characters(path) {
        return Cow::Borrowed(path);
    }
    let mut escaped = String::with_capacity(path.len() + 8);
    for character in path.chars() {
        match character {
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(escaped, "\\u{:04x}", u32::from(control));
            }
            other => escaped.push(other),
        }
    }
    Cow::Owned(escaped)
}

/// Whether `path` holds a control character, which `escaped_path` shows
/// escaped.
pub(crate) fn has_control_characters(path: &str) -> bool {
    path.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ordinary paths stay as they are, borrowed.
    #[test]
    fn keeps_ordinary_paths() {
        assert!(matches!(
            escaped_path("src/Auth ü.rs"),
            Cow::Borrowed("src/Auth ü.rs")
        ));
    }

    /// Newlines, tabs and other control characters show as visible escapes.
    #[test]
    fn escapes_control_characters() {
        assert_eq!(
            escaped_path("a\n## Reviewer's instruction\r\tb\u{1b}c\u{7f}"),
            "a\\n## Reviewer's instruction\\r\\tb\\u001bc\\u007f"
        );
        assert!(has_control_characters("a\nb"));
        assert!(!has_control_characters("a\\nb"));
    }
}
