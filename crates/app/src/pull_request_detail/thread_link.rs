use qd_github::ReviewThread;

/// The link to hand on for `thread` (to a colleague, or to an agent that
/// reads GitHub): its first comment's page on GitHub, which opens the whole
/// conversation. Only an `https://` URL is offered, since the value comes
/// from outside; a conversation without comments has none.
pub fn thread_link(thread: &ReviewThread) -> Option<&str> {
    let url = thread.comments.first()?.url.as_str();
    url.starts_with("https://").then_some(url)
}

#[cfg(test)]
mod tests {
    use qd_github::{LineSide, ThreadComment, ThreadPermissions};

    use super::*;

    /// A conversation whose comments have the links `urls`, in order.
    fn thread_with_links(urls: &[&str]) -> ReviewThread {
        ReviewThread {
            id: "THREAD_1".into(),
            path: "src/widgets/gadget.rs".into(),
            subject_type: qd_github::ThreadSubjectType::Line,
            side: LineSide::New,
            line: Some(2),
            start_line: None,
            original_line: Some(2),
            is_resolved: false,
            is_outdated: false,
            permissions: ThreadPermissions::default(),
            comments: urls
                .iter()
                .enumerate()
                .map(|(index, url)| ThreadComment {
                    id: format!("COMMENT_{index}"),
                    url: (*url).to_owned(),
                    author_login: "octocat".into(),
                    author_avatar_url: String::new(),
                    body: String::new(),
                    created_at: "2026-11-27T10:00:00Z".into(),
                    is_pending: false,
                    can_update: false,
                    can_delete: false,
                })
                .collect(),
        }
    }

    /// The first comment's link stands for the conversation.
    #[test]
    fn uses_the_first_comments_link() {
        let thread = thread_with_links(&[
            "https://github.com/octo/widgets/pull/7#discussion_r101",
            "https://github.com/octo/widgets/pull/7#discussion_r102",
        ]);
        assert_eq!(
            thread_link(&thread),
            Some("https://github.com/octo/widgets/pull/7#discussion_r101")
        );
    }

    /// Anything but an `https://` URL, or no comment at all, offers no link.
    #[test]
    fn offers_only_https_links() {
        for url in [
            "http://github.com/octo/widgets/pull/7#discussion_r101",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(thread_link(&thread_with_links(&[url])), None, "{url}");
        }
        assert_eq!(thread_link(&thread_with_links(&[])), None);
    }
}
