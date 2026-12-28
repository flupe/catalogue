//! Opening the database.

use std::path::Path;

use anyhow::ensure;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{Connection, Result, functions::FunctionFlags};
use url::Url;

use crate::formula::UrlPrefix;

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
    ensure!(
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
