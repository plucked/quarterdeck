use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::UiStateStore;
use crate::ui_state_store::SINGLE_ROW_ID;

impl UiStateStore {
    /// Whether viewed marks are also sent to GitHub; none before it was saved.
    pub fn mark_viewed_on_github(&self) -> Result<Option<bool>> {
        Ok(self
            .connection()
            .query_row(
                "SELECT mark_viewed_on_github FROM github_settings WHERE id = ?1",
                [SINGLE_ROW_ID],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Saves whether viewed marks are also sent to GitHub.
    pub fn put_mark_viewed_on_github(&self, enabled: bool) -> Result<()> {
        self.connection().execute(
            "INSERT INTO github_settings (id, mark_viewed_on_github) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET mark_viewed_on_github = excluded.mark_viewed_on_github",
            params![SINGLE_ROW_ID, enabled],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh database has no choice saved; each saved choice reads back.
    #[test]
    fn mark_viewed_on_github_round_trips() {
        let store = UiStateStore::open_in_memory().unwrap();
        assert_eq!(store.mark_viewed_on_github().unwrap(), None);
        store.put_mark_viewed_on_github(false).unwrap();
        assert_eq!(store.mark_viewed_on_github().unwrap(), Some(false));
        store.put_mark_viewed_on_github(true).unwrap();
        assert_eq!(store.mark_viewed_on_github().unwrap(), Some(true));
    }
}
