//! The database: opening it, who can read what, and finding things by name.
//!
//! The tables are described in `migrations/`.

use std::{path::Path, str::FromStr};

use jiff::civil::Date;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{
    Connection, Error, OptionalExtension, Params, Result, Row, ToSql, Transaction,
    functions::FunctionFlags,
    params, params_from_iter,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, Type, ValueRef},
};
use url::Url;

use crate::{
    formula::{Formula, UrlPrefix},
    model::{Content, Id, Name, Object, Person},
};

/// The changes to the tables since the first version, in order: see the folder
/// `migrations`. Never modify one that is already in use: add another.
mod migrations {
    refinery::embed_migrations!("migrations");
}

/// Several connections to the database. Each can only do one thing at a time, but
/// they can all read at once, even while one of them writes.
pub type Pool = r2d2::Pool<SqliteConnectionManager>;

/// Opens the database, and creates it if needed.
pub fn open(path: &Path) -> anyhow::Result<Pool> {
    create_tables(&mut Connection::open(path)?)?;
    let manager = SqliteConnectionManager::file(path).with_init(set_up);
    Ok(Pool::new(manager)?)
}

/// An empty database that is never written to a file.
pub fn open_in_memory() -> anyhow::Result<Pool> {
    let manager = SqliteConnectionManager::memory().with_init(set_up);
    // Without a file, connections don't wait for each other: they fail.
    let pool = Pool::builder().max_size(1).build(manager)?;
    create_tables(&mut *pool.get()?)?;
    Ok(pool)
}

fn create_tables(db: &mut Connection) -> anyhow::Result<()> {
    // Otherwise, our tables would be added to the file of another program.
    let (tables, ours): (u32, bool) = db.query_row(
        "SELECT count(*), coalesce(max(name = 'refinery_schema_history'), 0)
         FROM sqlite_schema WHERE type = 'table'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    anyhow::ensure!(
        tables == 0 || ours,
        "this database wasn't made by this version of Catalogue"
    );
    // Lets others read during a write. The file remembers it.
    db.pragma_update(None, "journal_mode", "wal")?;
    migrations::migrations::runner().run(db)?;
    Ok(())
}

/// What SQLite forgets when a connection is closed.
fn set_up(db: &mut Connection) -> Result<()> {
    db.pragma_update(None, "foreign_keys", true)?;
    // Makes `UrlPrefix::matches` available in SQL.
    db.create_scalar_function(
        "url_matches",
        3,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |args| {
            let prefix = UrlPrefix {
                host: args.get(0)?,
                path: args.get(1)?,
            };
            // Only bookmarks have an address.
            let url: Option<String> = args.get(2)?;
            let url = url.and_then(|url| Url::parse(&url).ok());
            Ok(url.is_some_and(|url| prefix.matches(&url)))
        },
    )
}

/// Everyone that `person` counts as: themselves, their groups, and everyone. They
/// can read an object if one of these is its owner or a reader.
pub fn identities(db: &Connection, person: &Person) -> Result<Vec<Person>> {
    let mut all = vec![person.clone()];
    if let Person::User(name) = person {
        let mut groups = db.prepare_cached("SELECT person FROM membership WHERE user = ?")?;
        for group in groups.query_map([name], |row| row.get(0))? {
            all.push(group?);
        }
    }
    if *person != Person::Public {
        all.extend([Person::SignedUsers, Person::Public]);
    }
    Ok(all)
}

/// Replaces the groups of a user, whose name is given without `u:`.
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
/// This is the only place that decides who can read what. What is in the trash
/// isn't readable, so it doesn't exist for anyone.
pub fn readable(identities: &[String]) -> String {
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

/// The tag or query with this name, if `viewer` can read it. A short name means
/// one's own, or else a public one.
pub fn find(db: &Connection, viewer: &Person, name: &Name) -> Result<Option<Id>> {
    let identities = identities(db, viewer)?;
    let owned_by = |owner: &Person| {
        let id = db
            .prepare_cached(
                "SELECT id FROM object WHERE owner = ? AND key = ? AND trashed IS NULL",
            )?
            .query_row(params![owner, name.key.to_string()], |row| row.get(0))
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

/// An object, as it is in the database.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Id,
    pub object: Object,
}

/// The objects that satisfy a condition in SQL, which an order can follow. This
/// doesn't check any permission: see [`readable`].
pub fn select(db: &Connection, condition: &str, params: impl Params) -> Result<Vec<Entry>> {
    db.prepare_cached(&format!("SELECT * FROM object WHERE {condition}"))?
        .query_map(params, |row| read_entry(db, row))?
        .collect()
}

fn read_entry(db: &Connection, row: &Row) -> Result<Entry> {
    let id = row.get("id")?;
    let content = match row.get_ref("kind")?.as_str()? {
        "bookmark" => Content::Bookmark {
            url: parse(row, "url")?,
        },
        "tag" => Content::Tag {
            key: parse(row, "key")?,
        },
        _ => Content::Query {
            key: parse(row, "key")?,
            formula: row.get("formula")?,
            open: row.get("open")?,
        },
    };
    let readers = db
        .prepare_cached("SELECT person FROM reader WHERE object = ?")?
        .query_map([id], |row| row.get(0))?
        .collect::<Result<_>>()?;
    Ok(Entry {
        id,
        object: Object {
            title: row.get("title")?,
            owner: row.get("owner")?,
            readers,
            creator: row.get("creator")?,
            created: parse(row, "created")?,
            content,
            description: row.get("description")?,
        },
    })
}

/// Reads a column that contains the text of a `T`.
fn parse<T>(row: &Row, column: &str) -> Result<T>
where
    T: FromStr<Err: std::error::Error + Send + Sync + 'static>,
{
    let index = row.as_ref().column_index(column)?;
    let text = row.get_ref(index)?.as_str()?;
    text.parse()
        .map_err(|error| Error::FromSqlConversionFailure(index, Type::Text, Box::new(error)))
}

/// Adds an object. This doesn't check any permission.
pub fn add(db: &Transaction, object: &Object) -> Result<Id> {
    save(db, None, object)
}

/// Replaces everything in an object, except its kind, creator and date. This doesn't
/// check any permission.
pub fn replace(db: &Transaction, id: Id, object: &Object) -> Result<()> {
    save(db, Some(id), object)?;
    Ok(())
}

/// Without an id, adds the object.
fn save(db: &Transaction, id: Option<Id>, object: &Object) -> Result<Id> {
    let (url, formula, open) = match &object.content {
        Content::Bookmark { url } => (Some(url.as_str()), None, None),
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
               formula = excluded.formula, open = excluded.open \
             RETURNING id",
        )?
        .query_row(
            params![
                id,
                object.kind().to_string(),
                object.creator,
                object.created.to_string(),
                object.title,
                object.description,
                object.owner,
                url,
                object.key().map(ToString::to_string),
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

/// Tags an object. Does nothing if it's already tagged. This doesn't check any
/// permission.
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

/// This doesn't check any permission.
pub fn remove_tagging(db: &Transaction, tag: Id, target: Id) -> Result<()> {
    db.execute(
        "DELETE FROM tagging WHERE tag = ? AND target = ?",
        [tag, target],
    )?;
    Ok(())
}

/// Moves an object to the trash, or restores it. This doesn't check any permission.
pub fn set_trashed(db: &Transaction, id: Id, trashed: bool) -> Result<()> {
    db.execute(
        "UPDATE object SET trashed = iif(?, datetime('now'), NULL) WHERE id = ?",
        params![trashed, id],
    )?;
    Ok(())
}

impl ToSql for Person {
    fn to_sql(&self) -> Result<ToSqlOutput<'_>> {
        Ok(self.to_string().into())
    }
}

impl FromSql for Person {
    fn column_result(value: ValueRef) -> FromSqlResult<Self> {
        value.as_str()?.parse().map_err(FromSqlError::other)
    }
}

impl ToSql for Formula {
    fn to_sql(&self) -> Result<ToSqlOutput<'_>> {
        Ok(self.to_stored().into())
    }
}

impl FromSql for Formula {
    fn column_result(value: ValueRef) -> FromSqlResult<Self> {
        Self::from_stored(value.as_str()?).map_err(FromSqlError::other)
    }
}
