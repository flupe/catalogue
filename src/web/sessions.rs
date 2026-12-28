//! Keeps the sessions in the database, so that people stay logged in when the
//! server restarts. The library tower-sessions decides what to do with them.

use async_trait::async_trait;
use rusqlite::{OptionalExtension, Transaction, params};
use tower_sessions::{
    SessionStore,
    cookie::time::OffsetDateTime,
    session::{Id, Record},
    session_store::{Error, Result},
};

use super::Database;

#[derive(Clone, Debug)]
pub struct Sessions(pub Database);

#[async_trait]
impl SessionStore for Sessions {
    async fn create(&self, record: &mut Record) -> Result<()> {
        // Ids are random, so this practically never happens.
        while self.load(&record.id).await?.is_some() {
            record.id = Id::default();
        }
        self.save(record).await
    }

    async fn save(&self, record: &Record) -> Result<()> {
        let id = record.id.to_string();
        let expires = record.expiry_date.unix_timestamp();
        let record = serde_json::to_string(record).map_err(|e| Error::Encode(e.to_string()))?;
        let save = move |db: &Transaction| -> rusqlite::Result<()> {
            // The only time we need to remove the old ones is when adding some.
            db.execute("DELETE FROM session WHERE expires <= ?", [now()])?;
            db.execute(
                "INSERT OR REPLACE INTO session (id, expires, record) VALUES (?, ?, ?)",
                params![id, expires, record],
            )?;
            Ok(())
        };
        self.0.run(save).await.map_err(backend)
    }

    async fn load(&self, id: &Id) -> Result<Option<Record>> {
        let id = id.to_string();
        let load = move |db: &Transaction| {
            db.query_row(
                "SELECT record FROM session WHERE id = ? AND expires > ?",
                params![id, now()],
                |row| row.get::<_, String>(0),
            )
            .optional()
        };
        let record = self.0.run(load).await.map_err(backend)?;
        record
            .map(|record| serde_json::from_str(&record))
            .transpose()
            .map_err(|e| Error::Decode(e.to_string()))
    }

    async fn delete(&self, id: &Id) -> Result<()> {
        let id = id.to_string();
        let delete = move |db: &Transaction| db.execute("DELETE FROM session WHERE id = ?", [id]);
        self.0.run(delete).await.map_err(backend)?;
        Ok(())
    }
}

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

fn backend(error: rusqlite::Error) -> Error {
    Error::Backend(error.to_string())
}
