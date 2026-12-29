//! Who can read what.

use rusqlite::{Connection, Result, Transaction, params, params_from_iter};

use crate::model::{Id, Person};

/// Everyone that `person` counts as: themselves, their groups, and everyone. They
/// can read an object if one of these is its owner or a reader.
pub fn identities(db: &Connection, person: &Person) -> Result<Vec<Person>> {
    let groups = match person {
        Person::User(name) => db
            .prepare_cached("SELECT person FROM membership WHERE user = ?")?
            .query_map([name], |row| row.get(0))?
            .collect::<Result<_>>()?,
        _ => vec![],
    };
    Ok(counts_as(person, groups))
}

/// The same as [`identities`], for someone whose groups are known.
pub fn counts_as(person: &Person, groups: Vec<Person>) -> Vec<Person> {
    let mut all = vec![person.clone()];
    all.extend(groups);
    if *person != Person::Public {
        all.extend([Person::SignedUsers, Person::Public]);
    }
    all
}

/// Each user, whose name is without `~`, with one of their groups.
pub fn groups(db: &Connection) -> Result<Vec<(String, Person)>> {
    db.prepare_cached("SELECT user, person FROM membership")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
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
    Ok(())
}

/// The SQL condition for a row of `object` to be readable. `identities` are the
/// names of the SQL parameters that contain the [`identities`] of the person.
///
/// What is in the trash isn't readable, so it doesn't exist for anyone. This is only
/// for changes, which must see what they have just saved. For the rest, see
/// `src/engine/view.rs`.
fn readable(identities: &[String]) -> String {
    let persons = identities.join(", ");
    format!(
        "(object.trashed IS NULL AND (object.owner IN ({persons}) OR EXISTS (\
         SELECT 1 FROM reader WHERE object = object.id AND person IN ({persons}))))"
    )
}

/// Can someone with these [`identities`] read this object?
pub fn can_read(db: &Connection, identities: &[Person], object: Id) -> Result<bool> {
    let params: Vec<_> = (1..=identities.len()).map(|i| format!("?{i}")).collect();
    let readable = readable(&params);
    db.prepare_cached(&format!(
        "SELECT 1 FROM object WHERE id = {object} AND {readable}"
    ))?
    .exists(params_from_iter(identities))
}
