//! What each user has chosen. Names are without `~`.

use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Transaction;
use crate::model::Id;

/// The tag that the sidebar shows, if the user has chosen one. They may not be able to
/// read it any more.
pub fn sidebar(db: &Connection, user: &str) -> Result<Option<Id>> {
    let mut query = db.prepare_cached("SELECT sidebar FROM setting WHERE user = ?")?;
    Ok(query
        .query_row([user], |row| row.get(0))
        .optional()?
        .flatten())
}

/// The graph doesn't need to know.
pub fn set_sidebar(db: &Transaction, user: &str, tag: Option<Id>) -> Result<()> {
    db.execute(
        "INSERT INTO setting (user, sidebar) VALUES (?, ?)
         ON CONFLICT (user) DO UPDATE SET sidebar = excluded.sidebar",
        params![user, tag],
    )?;
    Ok(())
}
