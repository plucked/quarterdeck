use crate::RepoRef;

/// The URL prefixes a pasted GitHub link may start with, before `owner/name/…`.
const GITHUB_URL_PREFIXES: [&str; 6] = [
    "https://github.com/",
    "http://github.com/",
    "https://www.github.com/",
    "http://www.github.com/",
    "www.github.com/",
    "github.com/",
];
/// The path segment before a pull request's number in its GitHub link.
const PULL_SEGMENT: &str = "pull";
/// What chat and Markdown put around a pasted link or reference: angle
/// brackets, parentheses, brackets, quotes and backticks.
const WRAPPING_CHARACTERS: &[char] = &['<', '>', '(', ')', '[', ']', '"', '\'', '`'];
/// Sentence punctuation that may follow a pasted link or reference.
const TRAILING_PUNCTUATION: &[char] = &['.', ',', ';', ':', '!'];

/// A pull request as a person types or pastes it: `123` or `#123` (the
/// repository left open), `owner/name#123`, or its GitHub link
/// (`https://github.com/owner/name/pull/123`, with or without the scheme,
/// anything after the number allowed: `/files`, `#discussion_r1`, `?w=1`),
/// also wrapped as chat or Markdown pastes it (`<…>`, `(…)`, quotes,
/// backticks) or followed by a sentence's `.,;:!`. Read by [`Self::parse`];
/// nothing else is a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullRequestReference {
    /// Only the number: it may be in any repository.
    Number(u64),
    /// The number in a named repository.
    InRepository { repo: RepoRef, number: u64 },
}

impl PullRequestReference {
    /// Reads `text` (trimmed, without wrapping characters and trailing
    /// punctuation); `None` when it is no reference. A number is at least 1
    /// (leading zeros are ignored).
    pub fn parse(text: &str) -> Option<Self> {
        let text = without_wrapping(text);

        // A link names the repository and the number in its path.
        if let Some(path) = GITHUB_URL_PREFIXES
            .iter()
            .find_map(|prefix| strip_prefix_ignoring_case(text, prefix))
        {
            return Self::from_link_path(path);
        }

        // `owner/name#123` names both; `123` or `#123` only the number.
        if let Some((repository, number)) = text.rsplit_once('#')
            && !repository.is_empty()
        {
            let repo = parse_repository(repository)?;
            return Some(Self::InRepository {
                repo,
                number: parse_number(number)?,
            });
        }
        parse_number(text.strip_prefix('#').unwrap_or(text)).map(Self::Number)
    }

    /// Reads the `owner/name/pull/123…` path of a link.
    fn from_link_path(path: &str) -> Option<Self> {
        let mut segments = path.split('/');
        let owner = segments.next()?;
        let name = segments.next()?;
        if segments.next()? != PULL_SEGMENT {
            return None;
        }
        // The number ends where a fragment or query starts (`123#discussion_r1`, `123?w=1`).
        let number_segment = segments.next()?;
        let number = number_segment
            .split(['#', '?'])
            .next()
            .and_then(parse_number)?;
        Some(Self::InRepository {
            repo: parse_repository(&format!("{owner}/{name}"))?,
            number,
        })
    }
}

/// `text` trimmed, without the wrapping characters around it and the
/// sentence punctuation after it, in any order (`(<https://…/pull/1>).`).
fn without_wrapping(text: &str) -> &str {
    text.trim()
        .trim_start_matches(WRAPPING_CHARACTERS)
        .trim_end_matches(|character: char| {
            WRAPPING_CHARACTERS.contains(&character) || TRAILING_PUNCTUATION.contains(&character)
        })
        .trim()
}

/// `text` without `prefix`, compared without regard to ASCII case (a
/// pasted `HTTPS://GitHub.com/` is the same link).
fn strip_prefix_ignoring_case<'text>(text: &'text str, prefix: &str) -> Option<&'text str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// `owner/name` exactly: two segments of a repository's characters.
fn parse_repository(text: &str) -> Option<RepoRef> {
    (text.matches('/').count() == 1)
        .then(|| RepoRef::parse_input(text))
        .flatten()
}

/// A pull request number: ASCII digits only, at least 1.
fn parse_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|number| *number > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widgets() -> RepoRef {
        RepoRef {
            owner: "octo".into(),
            name: "widgets".into(),
        }
    }

    /// A bare number, with or without `#`, leaves the repository open.
    #[test]
    fn reads_bare_numbers() {
        for text in ["123", "#123", " #123 ", "#0123", "(#123).", "`123`"] {
            assert_eq!(
                PullRequestReference::parse(text),
                Some(PullRequestReference::Number(123)),
                "{text}"
            );
        }
    }

    /// `owner/name#number` and links name the repository and the number.
    #[test]
    fn reads_repository_references_and_links() {
        let expected = Some(PullRequestReference::InRepository {
            repo: widgets(),
            number: 123,
        });
        for text in [
            "octo/widgets#123",
            "https://github.com/octo/widgets/pull/123",
            "http://github.com/octo/widgets/pull/123",
            "github.com/octo/widgets/pull/123",
            "www.github.com/octo/widgets/pull/123",
            "HTTPS://GitHub.com/octo/widgets/pull/123",
            "https://github.com/octo/widgets/pull/123/",
            "https://github.com/octo/widgets/pull/123/files",
            "https://github.com/octo/widgets/pull/123/changes",
            "https://github.com/octo/widgets/pull/123#discussion_r456",
            "https://github.com/octo/widgets/pull/123/files#diff-abc",
            "https://github.com/octo/widgets/pull/123?w=1",
            " https://github.com/octo/widgets/pull/123 ",
            "<https://github.com/octo/widgets/pull/123>",
            "(https://github.com/octo/widgets/pull/123)",
            "[https://github.com/octo/widgets/pull/123]",
            "\"https://github.com/octo/widgets/pull/123\"",
            "'octo/widgets#123'",
            "`octo/widgets#123`",
            "https://github.com/octo/widgets/pull/123.",
            "https://github.com/octo/widgets/pull/123,",
            "https://github.com/octo/widgets/pull/123;",
            "https://github.com/octo/widgets/pull/123:",
            "https://github.com/octo/widgets/pull/123!",
            "(<https://github.com/octo/widgets/pull/123>).",
            "octo/widgets#123.",
        ] {
            assert_eq!(PullRequestReference::parse(text), expected, "{text}");
        }
    }

    /// Anything else is no reference: words, zero, issues and other pages,
    /// a repository alone, a number with more after it.
    #[test]
    fn refuses_everything_else() {
        for text in [
            "",
            "#",
            "()",
            "0",
            "#0",
            "12a",
            "fix 12",
            "-5",
            "octo/widgets",
            "octo/widgets#",
            "octo/widgets#x",
            "octo#12",
            "a/b/c#12",
            "octo widgets#12",
            "https://github.com/octo/widgets",
            "https://github.com/octo/widgets/issues/123",
            "https://github.com/octo/widgets/pull/",
            "https://github.com/octo/widgets/pull/abc",
            "https://example.com/octo/widgets/pull/123",
            "99999999999999999999999",
        ] {
            assert_eq!(PullRequestReference::parse(text), None, "{text}");
        }
    }
}
