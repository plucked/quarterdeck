//! `one_line_text`: a path part made safe to show on one line.

use gpui::SharedString;

/// `text` with every control character (a newline, a tab) replaced by a
/// space. Paths come from other people's repositories, and gpui's
/// `shape_line` asserts it gets no newline; the label shows one line.
pub fn one_line_text(text: &str) -> SharedString {
    if text.contains(char::is_control) {
        text.replace(char::is_control, " ").into()
    } else {
        SharedString::from(text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Newlines and tabs in a folder name become spaces; other text stays.
    #[test]
    fn control_characters_become_spaces() {
        assert_eq!(one_line_text("src/odd\nfolder\t/"), "src/odd folder /");
        assert_eq!(one_line_text("src/widgets/"), "src/widgets/");
    }
}
