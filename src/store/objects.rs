//! Objects and taggings.
//!
//! Only [`find`] checks permissions. The rest is for `viewer` and `editor`, which
//! must do it.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::{
    Connection, Error, OptionalExtension, Params, Result, Row, Transaction, params, types::Type,
};
use url::Url;

use super::permissions::{can_read, identities};
use crate::model::{Content, Id, Kind, Name, Object, Person};

/// The tag or query with this name, if `viewer` can read it. A short name means
/// one's own, or else a public one.
pub fn find(db: &Connection, viewer: &Person, name: &Name) -> Result<Option<Id>> {
    let identities = identities(db, viewer)?;
    let owned_by = |owner: &Person| {
        let id = db
            .prepare_cached(
                "SELECT id FROM object WHERE owner = ? AND key = ? AND trashed IS NULL",
            )?
            .query_row(params![owner, name.key], |row| row.get(0))
            .optional()?;
        Ok(match id {
            Some(id) if can_read(db, &identities, id)? => Some(id),
            _ => None,
        })
    };
    match &name.owner {
        Some(owner) => owned_by(owner),
        None => match owned_by(viewer)? {
            Some(id) => Ok(Some(id)),
            None => owned_by(&Person::Public),
        },
    }
}

/// The first bookmark with this address that someone with these [`identities`] can read.
pub fn find_address(db: &Connection, identities: &[Person], url: &Url) -> Result<Option<Id>> {
    let mut ids = db.prepare_cached("SELECT id FROM object WHERE url = ? ORDER BY id")?;
    for id in ids.query_map([url.as_str()], |row| row.get(0))? {
        let id = id?;
        if can_read(db, identities, id)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// An object, if someone with these [`identities`] can read it.
pub fn get(db: &Connection, identities: &[Person], id: Id) -> Result<Option<Entry>> {
    if can_read(db, identities, id)? {
        Ok(select(db, "id = ?", [id])?.pop())
    } else {
        Ok(None)
    }
}

/// An object, as it is in the database.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Id,
    /// Increases when the object is replaced.
    pub version: i64,
    pub object: Object,
}

/// The objects that satisfy a condition in SQL, which an order can follow.
pub fn select(db: &Connection, condition: &str, params: impl Params) -> Result<Vec<Entry>> {
    db.prepare_cached(&format!("SELECT * FROM object WHERE {condition}"))?
        .query_map(params, |row| {
            let readers = db
                .prepare_cached("SELECT person FROM reader WHERE object = ?")?
                .query_map([row.get::<_, Id>("id")?], |row| row.get(0))?
                .collect::<Result<_>>()?;
            read_entry(row, readers)
        })?
        .collect()
}

/// All the objects, except those in the trash.
pub fn objects(db: &Connection) -> Result<Vec<Entry>> {
    let mut readers: HashMap<Id, Vec<Person>> = HashMap::new();
    for reader in db
        .prepare_cached("SELECT object, person FROM reader")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
    {
        let (object, person) = reader?;
        readers.entry(object).or_default().push(person);
    }
    db.prepare_cached("SELECT * FROM object WHERE trashed IS NULL")?
        .query_map([], |row| {
            let readers = readers.remove(&row.get("id")?);
            read_entry(row, readers.unwrap_or_default())
        })?
        .collect()
}

/// Each tag, with something tagged with it. Either can be in the trash.
pub fn taggings(db: &Connection) -> Result<Vec<(Id, Id)>> {
    db.prepare_cached("SELECT tag, target FROM tagging")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// The description of an object, in Markdown.
pub fn description(db: &Connection, id: Id) -> Result<String> {
    db.prepare_cached("SELECT description FROM object WHERE id = ?")?
        .query_row([id], |row| row.get(0))
}

fn read_entry(row: &Row, readers: Vec<Person>) -> Result<Entry> {
    let content = match row.get("kind")? {
        Kind::Bookmark => Content::Bookmark {
            url: row.get("url")?,
        },
        Kind::Tag => Content::Tag {
            key: row.get("key")?,
        },
        Kind::Query => Content::Query {
            key: row.get("key")?,
            formula: row.get("formula")?,
            open: row.get("open")?,
        },
    };
    Ok(Entry {
        id: row.get("id")?,
        version: row.get("version")?,
        object: Object {
            title: row.get("title")?,
            owner: row.get("owner")?,
            readers,
            creator: row.get("creator")?,
            created: read_date(row, "created")?,
            content,
        },
    })
}

/// `rusqlite` can only read the dates of another version of `jiff`.
fn read_date(row: &Row, column: &str) -> Result<Date> {
    let index = row.as_ref().column_index(column)?;
    (row.get_ref(index)?.as_str()?.parse())
        .map_err(|error| Error::FromSqlConversionFailure(index, Type::Text, Box::new(error)))
}

/// Adds an object.
pub fn add(db: &Transaction, object: &Object, description: &str) -> Result<Id> {
    save(db, None, object, description)
}

/// Replaces everything in an object, except its kind, creator and date.
pub fn replace(db: &Transaction, id: Id, object: &Object, description: &str) -> Result<()> {
    save(db, Some(id), object, description)?;
    Ok(())
}

/// Without an id, adds the object.
fn save(db: &Transaction, id: Option<Id>, object: &Object, description: &str) -> Result<Id> {
    let (url, formula, open) = match &object.content {
        Content::Bookmark { url } => (Some(url), None, None),
        Content::Tag { .. } => (None, None, None),
        Content::Query { formula, open, .. } => (None, Some(formula), Some(open)),
    };
    let id = db
        .prepare_cached(
            "INSERT INTO object \
               (id, kind, creator, created, title, description, owner, url, key, formula, open) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET \
               title = excluded.title, description = excluded.description, \
               owner = excluded.owner, url = excluded.url, key = excluded.key, \
               formula = excluded.formula, open = excluded.open, \
               version = version + 1 \
             RETURNING id",
        )?
        .query_row(
            params![
                id,
                object.kind(),
                object.creator,
                object.created.to_string(),
                object.title,
                description,
                object.owner,
                url,
                object.key(),
                formula,
                open,
            ],
            |row| row.get(0),
        )?;
    db.execute("DELETE FROM reader WHERE object = ?", [id])?;
    for reader in &object.readers {
        db.prepare_cached("INSERT OR IGNORE INTO reader VALUES (?, ?)")?
            .execute(params![id, reader])?;
    }
    Ok(id)
}

/// Tags an object. Does nothing if it's already tagged.
pub fn add_tagging(
    db: &Transaction,
    tag: Id,
    target: Id,
    creator: &str,
    created: Date,
) -> Result<()> {
    db.prepare_cached("INSERT OR IGNORE INTO tagging VALUES (?, ?, ?, ?)")?
        .execute(params![tag, target, creator, created.to_string()])?;
    Ok(())
}

/// Does nothing if it isn't tagged.
pub fn remove_tagging(db: &Transaction, tag: Id, target: Id) -> Result<()> {
    db.execute(
        "DELETE FROM tagging WHERE tag = ? AND target = ?",
        [tag, target],
    )?;
    Ok(())
}

/// Moves an object to the trash, or restores it.
pub fn set_trashed(db: &Transaction, id: Id, trashed: bool) -> Result<()> {
    db.execute(
        "UPDATE object SET trashed = iif(?, datetime('now'), NULL) WHERE id = ?",
        params![trashed, id],
    )?;
    Ok(())
}
