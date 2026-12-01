use qd_github::GitHubClient;

/// Whether the app can talk to GitHub: a client exists, or the app runs on
/// cached data only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitHubConnection {
    Connected,
    Offline,
}

impl GitHubConnection {
    /// The connection of `github`, the services' client or why there is none.
    pub fn of(github: &Result<GitHubClient, String>) -> Self {
        match github {
            Ok(_) => Self::Connected,
            Err(_) => Self::Offline,
        }
    }
}
