//! Objects and taggings.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::{Connection, Error, Result, Row, Transaction, params, types::Type};

use crate::model::{Content, Id, Kind, Object, Person};

/// An object, as it is in the database.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Id,
    /// Increases when the object is replaced.
    pub version: i64,
    pub object: Object,
}

/// All the objects, then what is in the trash, starting with the last deleted.
pub fn objects(db: &Connection) -> Result<(Vec<Entry>, Vec<Entry>)> {
    let mut readers: HashMap<Id, Vec<Person>> = HashMap::new();
    for reader in db
        .prepare_cached("SELECT object, person FROM reader")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
    {
        let (object, person) = reader?;
        readers.entry(object).or_default().push(person);
    }
    let (mut objects, mut trash) = (vec![], vec![]);
    // Not the descriptions, which can be long.
    let mut all = db.prepare_cached(
        "SELECT id, kind, title, owner, creator, created, trashed, url, key, formula, open, version \
         FROM object ORDER BY trashed DESC, id DESC",
    )?;
    let mut rows = all.query([])?;
    while let Some(row) = rows.next()? {
        let readers = readers.remove(&row.get("id")?).unwrap_or_default();
        let is_trashed = row.get::<_, Option<String>>("trashed")?.is_some();
        let list = if is_trashed { &mut trash } else { &mut objects };
        list.push(read_entry(row, readers)?);
    }
    Ok((objects, trash))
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
