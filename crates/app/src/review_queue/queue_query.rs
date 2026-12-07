use qd_github::{PullRequest, PullRequestReference};

/// What the queue's search field asks for, read once per change of its
/// text: the words (lowercase, a number word also by its value) and, when
/// the whole text names a pull request (`owner/name#123`, a link, `#123`),
/// that reference.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueQuery {
    /// The text as typed, trimmed: what the empty tab's note quotes.
    text: String,
    /// The text split on whitespace.
    terms: Vec<QueryTerm>,
    /// The whole text read as a pull request reference, when it is one.
    reference: Option<PullRequestReference>,
}

/// One word of the query, prepared once per change of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct QueryTerm {
    /// The word, lowercase.
    text: String,
    /// For a number (`12`, `#012`, a pasted `` `#12` `` or `(#12).`), the
    /// decimal text of its value, which a pull request's number must contain.
    number: Option<String>,
}

impl QueryTerm {
    fn parse(word: &str) -> Self {
        let number = match PullRequestReference::parse(word) {
            Some(PullRequestReference::Number(number)) => Some(number.to_string()),
            Some(PullRequestReference::InRepository { .. }) | None => None,
        };
        Self {
            text: word.to_lowercase(),
            number,
        }
    }

    /// Whether it is found in `number` (as decimal text) or in `searched`,
    /// the pull request's lowercase searched fields.
    fn is_found(&self, number: &str, searched: &str) -> bool {
        self.number
            .as_deref()
            .is_some_and(|digits| number.contains(digits))
            || searched.contains(&self.text)
    }
}

impl QueueQuery {
    /// Reads the search field's `text`.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        Self {
            text: text.to_owned(),
            terms: text.split_whitespace().map(QueryTerm::parse).collect(),
            reference: PullRequestReference::parse(text),
        }
    }

    /// Whether nothing is asked for (every pull request matches).
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn reference(&self) -> Option<&PullRequestReference> {
        self.reference.as_ref()
    }

    /// Whether `pull_request` matches. A whole query that is a reference
    /// matches through it, however it was pasted: naming a repository,
    /// only that pull request; a bare number, the numbers containing it.
    /// Otherwise every word must be found (ignoring case) in its title,
    /// `#number`, author, head or base branch, or `owner/name`. An empty
    /// query matches everything.
    pub fn matches(&self, pull_request: &PullRequest) -> bool {
        match &self.reference {
            Some(PullRequestReference::InRepository { .. }) => self.is_referenced(pull_request),
            Some(PullRequestReference::Number(number)) => pull_request
                .number
                .to_string()
                .contains(&number.to_string()),
            None => {
                if self.terms.is_empty() {
                    return true;
                }
                // Each field lowercased once, whatever the number of words.
                let number = pull_request.number.to_string();
                let searched = searched_text(pull_request);
                self.terms
                    .iter()
                    .all(|term| term.is_found(&number, &searched))
            }
        }
    }

    /// Whether `pull_request` is exactly the one the query names: its
    /// number, in its repository when the query names one (case aside);
    /// never without a reference.
    pub fn is_referenced(&self, pull_request: &PullRequest) -> bool {
        match &self.reference {
            Some(PullRequestReference::InRepository { repo, number }) => {
                pull_request.number == *number && pull_request.repo.is_same_as(repo)
            }
            Some(PullRequestReference::Number(number)) => pull_request.number == *number,
            None => false,
        }
    }
}

/// `pull_request`'s searched fields, lowercase, one per line: title,
/// author, head and base branch, `owner/name`. A word holds no line break,
/// so it never matches across two fields.
fn searched_text(pull_request: &PullRequest) -> String {
    let branches = pull_request.branches.as_ref();
    [
        pull_request.title.as_str(),
        pull_request.author.login.as_str(),
        branches.map_or("", |branches| branches.head_ref.as_str()),
        branches.map_or("", |branches| branches.base_ref.as_str()),
        &pull_request.repo.full_name(),
    ]
    .join("\n")
    .to_lowercase()
}

#[cfg(test)]
mod tests {
    use qd_github::{PullRequestBranches, PullRequestState, RepoRef, User};

    use super::*;

    /// Pull request #1234 "Speed up the Gadget cache" by `ana` in
    /// `octo/widgets`, from `feature-a` into `main`.
    fn gadget_cache() -> PullRequest {
        PullRequest {
            id: 1,
            number: 1234,
            repo: RepoRef {
                owner: "octo".into(),
                name: "widgets".into(),
            },
            title: "Speed up the Gadget cache".into(),
            body: Some("not searched".into()),
            author: User {
                login: "ana".into(),
                avatar_url: String::new(),
            },
            html_url: String::new(),
            draft: false,
            state: PullRequestState::Open,
            created_at: String::new(),
            updated_at: String::new(),
            labels: Vec::new(),
            stack: None,
            branches: Some(PullRequestBranches {
                head_ref: "feature-a".into(),
                base_ref: "main".into(),
                head_repository: None,
                default_branch: None,
                revision: None,
            }),
            viewer_review: None,
            diff_stats: None,
        }
    }

    fn matches(query: &str) -> bool {
        QueueQuery::parse(query).matches(&gadget_cache())
    }

    /// An empty query (or only spaces) matches everything.
    #[test]
    fn empty_query_matches_all() {
        assert!(QueueQuery::parse("  ").is_empty());
        assert!(matches(""));
        assert!(matches("   "));
    }

    /// Each field is searched, ignoring case: title, author, both
    /// branches and `owner/name`; the body is not.
    #[test]
    fn matches_each_field_ignoring_case() {
        for query in [
            "gadget",
            "CACHE",
            "ana",
            "feature-a",
            "MAIN",
            "octo/widgets",
            "widgets",
            "octo",
        ] {
            assert!(matches(query), "{query}");
        }
        assert!(!matches("searched"));
    }

    /// Digits, with or without `#`, match numbers that contain their value
    /// (leading zeros ignored).
    #[test]
    fn number_terms_match_inside_the_number() {
        for query in [
            "1234",
            "#1234",
            "23",
            "#12",
            "012",
            "#0034",
            "`#1234`",
            "(#1234).",
            "<#12>",
            "ana `#12`",
            "(#1234). gadget",
        ] {
            assert!(matches(query), "{query}");
        }
        assert!(!matches("#999"));
        assert!(!matches("`#999`"));
        assert!(!matches("#"));
    }

    /// The referenced pull request is the one with exactly the named
    /// number (and repository, when named); words reference none.
    #[test]
    fn referenced_is_exact() {
        let pull_request = gadget_cache();
        assert!(QueueQuery::parse("#1234").is_referenced(&pull_request));
        assert!(QueueQuery::parse("OCTO/widgets#1234").is_referenced(&pull_request));
        assert!(!QueueQuery::parse("#123").is_referenced(&pull_request));
        assert!(!QueueQuery::parse("octo/gears#1234").is_referenced(&pull_request));
        assert!(!QueueQuery::parse("gadget").is_referenced(&pull_request));
    }

    /// Every word must match, each in any field.
    #[test]
    fn every_word_must_match() {
        assert!(matches("ana gadget #12"));
        assert!(matches("speed   main"));
        assert!(!matches("ana nothing"));
    }

    /// A reference naming a repository, typed or pasted as a link,
    /// matches exactly that pull request (repository case aside).
    #[test]
    fn repository_reference_matches_only_that_pull_request() {
        for query in [
            "octo/widgets#1234",
            "Octo/Widgets#1234",
            "https://github.com/octo/widgets/pull/1234/files",
        ] {
            assert!(matches(query), "{query}");
        }
        assert!(!matches("octo/widgets#123"));
        assert!(!matches("octo/gears#1234"));
    }

    /// The trimmed text and a whole-text reference are kept.
    #[test]
    fn keeps_text_and_reference() {
        let query = QueueQuery::parse("  #12 ");
        assert_eq!(query.text(), "#12");
        assert_eq!(query.reference(), Some(&PullRequestReference::Number(12)));
        assert_eq!(QueueQuery::parse("fix 12").reference(), None);
    }
}
