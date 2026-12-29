//! Using the database, which blocks, from requests, which must not.

#[cfg(test)]
mod tests;

use std::{
    sync::{Arc, PoisonError, RwLock, RwLockReadGuard},
    time::Instant,
};

use jiff::{ZonedDateTime, civil::Date};
use rusqlite::{Connection, TransactionBehavior};

use super::monitoring;
use crate::{
    engine::Graph,
    error::Error,
    store::{Pool, Transaction},
};

/// The database. Requests can read it at the same time, but SQLite only lets one
/// write at a time.
///
/// All changes must go through [`Database::write`]: with another program, the graph
/// wouldn't follow until the next day.
#[derive(Clone, Debug)]
pub struct Database {
    pool: Pool,
    /// Always in the same state as what is saved: nothing is saved without locking it.
    /// So whoever reads it sees the same state in both.
    graph: Arc<RwLock<Graph>>,
}

impl Database {
    pub fn new(pool: Pool) -> Result<Self, Error> {
        let graph = Graph::load(&*pool.get()?, today())?;
        monitoring::count(&graph);
        Ok(Self {
            pool,
            graph: Arc::new(RwLock::new(graph)),
        })
    }

    /// Runs `f` with everything in the same state.
    pub async fn read<T, E>(
        &self,
        f: impl FnOnce(&Transaction, &Graph) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        let this = self.clone();
        in_thread(move || {
            // Waits if all the connections are in use.
            let mut db = this.pool.get().map_err(Error::from)?;
            let graph = this.graph_of_today(&db)?;
            let transaction = db.transaction().map_err(Error::from)?;
            f(&transaction.into(), &graph)
        })
        .await
    }

    /// Runs `f`, and cancels all its changes if it fails. The graph doesn't follow the
    /// changes while it runs.
    pub async fn write<T, E>(
        &self,
        f: impl FnOnce(&Transaction, &Graph) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        let this = self.clone();
        in_thread(move || {
            let mut db = this.pool.get().map_err(Error::from)?;
            // Waits for the other writes from the start, rather than failing in the
            // middle. The graph must not be locked meanwhile, because they need it.
            let transaction: Transaction = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(Error::from)?
                .into();
            let result = f(&transaction, &*this.graph_of_today(&transaction)?)?;
            this.save(transaction)?;
            Ok(result)
        })
        .await
    }

    /// Saves the changes, and updates the graph.
    fn save(&self, transaction: Transaction) -> Result<(), Error> {
        let changes = transaction.changes()?;
        let mut graph = self.graph.write().unwrap_or_else(PoisonError::into_inner);
        let start = Instant::now();
        transaction.commit()?;
        graph.update(changes);
        monitoring::updated(&graph, start);
        Ok(())
    }

    /// The graph, loaded again if it's from another day: conditions like `after:30d`, and
    /// the date of what is added, depend on it. Also if updating it has failed, because
    /// it could then be wrong.
    ///
    /// Nothing can be saved until it's dropped.
    fn graph_of_today(&self, db: &Connection) -> Result<RwLockReadGuard<'_, Graph>, Error> {
        loop {
            // It's an error after a panic in the middle of an update.
            if let Ok(graph) = self.graph.read()
                && graph.today == today()
            {
                return Ok(graph);
            }
            let mut graph = self.graph.write().unwrap_or_else(PoisonError::into_inner);
            *graph = Graph::load(db, today())?;
            self.graph.clear_poison();
        }
    }
}

fn today() -> Date {
    ZonedDateTime::now().date()
}

/// Runs `f` in a separate thread, to let the server answer other requests.
async fn in_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(f).await {
        Ok(result) => result,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}
