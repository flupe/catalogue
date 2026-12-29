//! Who has logged in, their groups, and what is needed to update them.

use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Transaction;
use crate::model::Person;

/// The last login of a user.
pub struct LastLogin {
    /// To ask the provider about them again, if it gave one.
    pub refresh_token: Option<String>,
    /// For how many seconds we haven't asked.
    pub age: i64,
}

/// `None` if the user never logged in, or can't any more. Names are without `~`.
pub fn last_login(db: &Connection, user: &str) -> Result<Option<LastLogin>> {
    db.prepare_cached("SELECT refresh_token, unixepoch() - checked FROM login WHERE user = ?")?
        .query_row([user], |row| {
            Ok(LastLogin {
                refresh_token: row.get(0)?,
                age: row.get(1)?,
            })
        })
        .optional()
}

/// Saves what the provider has just said about a user.
pub fn save_login(
    db: &Transaction,
    user: &str,
    groups: &[Person],
    refresh_token: Option<&str>,
) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO login VALUES (?, ?, unixepoch())",
        params![user, refresh_token],
    )?;
    set_groups(db, user, groups)
}

/// Asking the provider didn't work: keep what we know until the next time.
pub fn postpone_check(db: &Transaction, user: &str) -> Result<()> {
    db.execute(
        "UPDATE login SET checked = unixepoch() WHERE user = ?",
        [user],
    )?;
    Ok(())
}

/// Ends all the sessions of a user, who can log in again if the provider agrees.
pub fn end_login(db: &Transaction, user: &str) -> Result<()> {
    db.execute("DELETE FROM login WHERE user = ?", [user])?;
    Ok(())
}

/// Each user, whose name is without `~`, with one of their groups.
pub(super) fn groups(db: &Connection) -> Result<Vec<(String, Person)>> {
    db.prepare_cached("SELECT user, person FROM membership ORDER BY user, person")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// The groups of a user, whose name is without `~`.
pub(super) fn groups_of(db: &Connection, user: &str) -> Result<Vec<Person>> {
    db.prepare_cached("SELECT person FROM membership WHERE user = ? ORDER BY person")?
        .query_map([user], |row| row.get(0))?
        .collect()
}

/// Replaces the groups of a user, whose name is given without `~`.
pub fn set_groups(db: &Transaction, user: &str, groups: &[Person]) -> Result<()> {
    db.execute("DELETE FROM membership WHERE user = ?", [user])?;
    for group in groups {
        db.execute(
            "INSERT OR IGNORE INTO membership VALUES (?, ?)",
            params![user, group],
        )?;
    }
    db.changed(|changed| _ = changed.users.insert(user.to_owned()));
    Ok(())
}
