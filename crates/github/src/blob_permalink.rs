use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use crate::RepoRef;

/// Where every permalink starts: GitHub's website.
const WEBSITE: &str = "https://github.com/";
/// The length of a full commit id (a SHA-1 in hex).
const FULL_COMMIT_LENGTH: usize = 40;
/// What a path segment keeps as it is in a link: letters, digits and
/// `-._~` (URL's unreserved characters); everything else is percent-encoded,
/// so spaces, `#`, `%`, `?` and non-ASCII names survive the round trip.
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A link to lines of a file at one commit on GitHub's website:
/// `https://github.com/{owner}/{repo}/blob/{commit}/{path}#L{first}` or
/// `…#L{first}-L{last}`. Alone on a comment's first line, GitHub renders it
/// as an embedded snippet of those lines, so a comment GitHub's API cannot
/// put on the lines (they are outside every hunk) is sent as a comment on
/// the file that shows them. The one place such a link is written and read
/// back, so the two cannot drift: only a full 40-character commit id, a
/// path without empty segments, and lines `1 ≤ first ≤ last`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobPermalink {
    repo: RepoRef,
    commit: String,
    path: String,
    first: u32,
    last: u32,
}

impl BlobPermalink {
    /// The link to lines `first..=last` of `path` at `commit` in `repo`;
    /// `None` unless `commit` is a full 40-character id, `path` has no
    /// empty segment, and `1 ≤ first ≤ last`.
    pub fn new(repo: &RepoRef, commit: &str, path: &str, first: u32, last: u32) -> Option<Self> {
        let is_valid = is_full_commit(commit)
            && path.split('/').all(is_path_segment)
            && first >= 1
            && first <= last;
        is_valid.then(|| Self {
            repo: repo.clone(),
            commit: commit.to_owned(),
            path: path.to_owned(),
            first,
            last,
        })
    }

    /// The repository the link is in.
    pub fn repo(&self) -> &RepoRef {
        &self.repo
    }

    /// The full commit id the lines are of.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The file's path at that commit, decoded.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The first line linked.
    pub fn first(&self) -> u32 {
        self.first
    }

    /// The last line linked (the first for one line).
    pub fn last(&self) -> u32 {
        self.last
    }

    /// The link: each path segment percent-encoded, `#L{first}` for one
    /// line, `#L{first}-L{last}` for several.
    pub fn url(&self) -> String {
        let path: Vec<String> = self
            .path
            .split('/')
            .map(|segment| utf8_percent_encode(segment, PATH_SEGMENT).to_string())
            .collect();
        let lines = if self.first == self.last {
            format!("L{}", self.first)
        } else {
            format!("L{}-L{}", self.first, self.last)
        };
        format!(
            "{WEBSITE}{}/{}/blob/{}/{}#{lines}",
            self.repo.owner,
            self.repo.name,
            self.commit,
            path.join("/")
        )
    }

    /// Reads a link written by [`Self::url`]; `None` for anything else: another
    /// host or scheme, a short or non-hex commit, a query, an empty,
    /// undecodable or differently encoded path segment, line numbers that are not plain digits
    /// (leading zeros included), zero, or a range ending before it starts.
    pub fn parse(url: &str) -> Option<Self> {
        let rest = url.strip_prefix(WEBSITE)?;
        let (location, fragment) = rest.split_once('#')?;
        let mut parts = location.splitn(5, '/');
        let (owner, name, blob, commit, path) = (
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
        );
        if blob != "blob" || !is_repository_part(owner) || !is_repository_part(name) {
            return None;
        }
        let segments: Option<Vec<String>> = path.split('/').map(decoded_segment).collect();
        let (first, last) = parse_lines(fragment)?;
        let repo = RepoRef {
            owner: owner.to_owned(),
            name: name.to_owned(),
        };
        Self::new(&repo, commit, &segments?.join("/"), first, last)
    }

    /// The body of a file comment about these lines: the link alone on the
    /// first line, a blank line, then `text`.
    pub fn comment_body(&self, text: &str) -> String {
        format!("{}\n\n{text}", self.url())
    }

    /// Reads a comment body written by [`Self::comment_body`]: the link on
    /// its first line and the text after the blank line (the rest as it is
    /// when there is no blank line); `None` when the first line is no link.
    pub fn read_comment_body(body: &str) -> Option<(Self, &str)> {
        let (first_line, rest) = body.split_once('\n').unwrap_or((body, ""));
        let link = Self::parse(first_line.strip_suffix('\r').unwrap_or(first_line))?;
        let text = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix('\n'))
            .unwrap_or(rest);
        Some((link, text))
    }
}

/// Whether `commit` is a full commit id: 40 hex digits.
fn is_full_commit(commit: &str) -> bool {
    commit.len() == FULL_COMMIT_LENGTH && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Whether `segment` can be one segment of a file's path: not empty, not
/// `.` or `..`, without a `/` (a decoded `%2F`).
fn is_path_segment(segment: &str) -> bool {
    !segment.is_empty() && segment != "." && segment != ".." && !segment.contains('/')
}

/// Whether `part` can be an owner or repository name in a link: letters,
/// digits, `-`, `_` and `.`, as GitHub allows.
fn is_repository_part(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// One path segment of a link, percent-decoded; `None` when it is not
/// UTF-8, not a path segment once decoded, or not encoded as
/// [`BlobPermalink::url`] encodes it (a raw `?`, a lowercase escape), so
/// only links written here read back.
fn decoded_segment(segment: &str) -> Option<String> {
    let decoded = percent_decode_str(segment).decode_utf8().ok()?;
    let is_canonical = utf8_percent_encode(&decoded, PATH_SEGMENT).to_string() == segment;
    (is_canonical && is_path_segment(&decoded)).then(|| decoded.into_owned())
}

/// The lines of a fragment `L{first}` or `L{first}-L{last}`.
fn parse_lines(fragment: &str) -> Option<(u32, u32)> {
    let lines = fragment.strip_prefix('L')?;
    match lines.split_once("-L") {
        Some((first, last)) => Some((line_number(first)?, line_number(last)?)),
        None => line_number(lines).map(|line| (line, line)),
    }
}

/// A line number written as plain digits without a leading zero.
fn line_number(digits: &str) -> Option<u32> {
    let is_plain = !digits.is_empty()
        && !digits.starts_with('0')
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    if is_plain { digits.parse().ok() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "8d0e4d1b891fa68ae8b14a40765448f6627420fe";

    fn repo() -> RepoRef {
        RepoRef {
            owner: "octo".into(),
            name: "widgets".into(),
        }
    }

    /// The link GitHub renders as a snippet, for one line and for a range.
    #[test]
    fn writes_the_link_github_renders() {
        let range = BlobPermalink::new(&repo(), HEAD, "README.md", 100, 110).unwrap();
        assert_eq!(
            range.url(),
            format!("https://github.com/octo/widgets/blob/{HEAD}/README.md#L100-L110")
        );
        let line = BlobPermalink::new(&repo(), HEAD, "src/a.rs", 98, 98).unwrap();
        assert_eq!(
            line.url(),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/a.rs#L98")
        );
    }

    /// Odd paths are encoded per segment and read back as they were.
    #[test]
    fn odd_paths_survive_the_round_trip() {
        for path in [
            "docs/with space.md",
            "src/#hash.rs",
            "src/100%.txt",
            "größe/café ünïcode.rs",
            "a/b?c&d=e+f.txt",
            "emoji/🦀.rs",
            "plain-name_1.2~x",
        ] {
            let link = BlobPermalink::new(&repo(), HEAD, path, 3, 7).unwrap();
            let url = link.url();
            assert!(!url.contains(' '), "{url}");
            assert_eq!(url.matches('#').count(), 1, "{url}");
            assert_eq!(BlobPermalink::parse(&url), Some(link), "{url}");
        }
        let encoded = BlobPermalink::new(&repo(), HEAD, "src/#hash 100%.rs", 1, 1)
            .unwrap()
            .url();
        assert!(
            encoded.ends_with("/src/%23hash%20100%25.rs#L1"),
            "{encoded}"
        );
    }

    /// Links that are nearly right are not read as permalinks.
    #[test]
    fn near_misses_do_not_parse() {
        let base = format!("https://github.com/octo/widgets/blob/{HEAD}/src/a.rs");
        for url in [
            format!("http://github.com/octo/widgets/blob/{HEAD}/src/a.rs#L1"),
            format!("https://www.github.com/octo/widgets/blob/{HEAD}/src/a.rs#L1"),
            format!("https://github.com/octo/widgets/tree/{HEAD}/src/a.rs#L1"),
            format!(
                "https://github.com/octo/widgets/blob/{}/src/a.rs#L1",
                &HEAD[..7]
            ),
            "https://github.com/octo/widgets/blob/main/src/a.rs#L1".to_owned(),
            format!(
                "https://github.com/octo/widgets/blob/{}x/src/a.rs#L1",
                &HEAD[..39]
            ),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src//a.rs#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/a%2Fb.rs#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/%FF.rs#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/a.rs?plain=1#L1"),
            format!("https://github.com//widgets/blob/{HEAD}/src/a.rs#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/with space.rs#L1"),
            format!("https://github.com/octo/widgets/blob/{HEAD}/src/%c3%a9.rs#L1"),
            base.clone(),
            format!("{base}#"),
            format!("{base}#L"),
            format!("{base}#L0"),
            format!("{base}#L05"),
            format!("{base}#L+5"),
            format!("{base}#L5-L3"),
            format!("{base}#L5-"),
            format!("{base}#L5-L"),
            format!("{base}#L5L6"),
            format!("{base}#L5-6"),
            format!("{base}#Lx"),
            format!("{base}#L5 "),
            format!(" {base}#L5"),
            format!("{base}#L5#L6"),
            format!("{base}#L99999999999"),
        ] {
            assert_eq!(BlobPermalink::parse(&url), None, "{url}");
        }
    }

    /// Only full commits, real segments and ordered lines make a link.
    #[test]
    fn refuses_what_it_cannot_link() {
        assert!(BlobPermalink::new(&repo(), &HEAD[..12], "a.rs", 1, 1).is_none());
        assert!(BlobPermalink::new(&repo(), HEAD, "", 1, 1).is_none());
        assert!(BlobPermalink::new(&repo(), HEAD, "/a.rs", 1, 1).is_none());
        assert!(BlobPermalink::new(&repo(), HEAD, "a.rs", 0, 1).is_none());
        assert!(BlobPermalink::new(&repo(), HEAD, "a.rs", 4, 3).is_none());
    }

    /// A file comment's body is the link, a blank line and the text, and
    /// reads back as both; a body whose first line is no link reads as none.
    #[test]
    fn comment_bodies_round_trip() {
        let link = BlobPermalink::new(&repo(), HEAD, "README.md", 100, 110).unwrap();
        let body = link.comment_body("Why so long?\n\nSecond paragraph.");
        assert_eq!(
            body,
            format!(
                "https://github.com/octo/widgets/blob/{HEAD}/README.md#L100-L110\n\nWhy so long?\n\nSecond paragraph."
            )
        );
        assert_eq!(
            BlobPermalink::read_comment_body(&body),
            Some((link.clone(), "Why so long?\n\nSecond paragraph."))
        );
        let windows = body.replacen('\n', "\r\n", 2);
        assert_eq!(
            BlobPermalink::read_comment_body(&windows).map(|(read, _)| read),
            Some(link.clone())
        );
        assert_eq!(
            BlobPermalink::read_comment_body(&link.url()),
            Some((link.clone(), ""))
        );
        assert_eq!(BlobPermalink::read_comment_body("Plain text"), None);
        assert_eq!(
            BlobPermalink::read_comment_body(&format!("See {}", link.url())),
            None
        );
    }
}
