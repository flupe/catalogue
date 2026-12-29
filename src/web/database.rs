//! Using the database, which blocks, from requests, which must not.

#[cfg(test)]
mod tests;

use std::sync::{Arc, PoisonError, RwLock};

use jiff::{ZonedDateTime, civil::Date};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::{engine::Graph, error::Error, store::Pool};

/// The database. Requests can read it at the same time, but SQLite only lets one
/// write at a time.
///
/// All changes must go through [`Database::write`]: with another program, the graph
/// wouldn't follow until the next change, or the next day.
#[derive(Clone, Debug)]
pub struct Database {
    pool: Pool,
    /// The last version of the graph. It's replaced at the same moment as a change is
    /// saved, so whoever holds the lock sees both in the same state.
    graph: Arc<RwLock<Arc<Graph>>>,
}

impl Database {
    pub fn new(pool: Pool) -> Result<Self, Error> {
        let graph = Graph::load(&pool.get()?.transaction()?, today())?;
        Ok(Self {
            pool,
            graph: Arc::new(RwLock::new(Arc::new(graph))),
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
            let (transaction, graph) = this.start_reading(&mut db)?;
            f(&transaction, &graph)
        })
        .await
    }

    fn start_reading<'a>(
        &self,
        db: &'a mut Connection,
    ) -> Result<(Transaction<'a>, Arc<Graph>), Error> {
        let (transaction, graph) = {
            let graph = self.graph.read().unwrap_or_else(PoisonError::into_inner);
            let transaction = db.transaction()?;
            // The state that a transaction sees is only chosen when it first reads.
            transaction.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
            (transaction, graph.clone())
        };
        let of_today = of_today(&transaction, &graph)?;
        if !Arc::ptr_eq(&of_today, &graph) {
            let mut current = self.graph.write().unwrap_or_else(PoisonError::into_inner);
            // Otherwise, something was changed since, and there is a more recent one.
            if Arc::ptr_eq(&current, &graph) {
                *current = of_today.clone();
            }
        }
        Ok((transaction, of_today))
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
            // middle.
            let transaction = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(Error::from)?;
            let graph = (this.graph.read())
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let graph = of_today(&transaction, &graph)?;
            let result = f(&transaction, &graph)?;
            let new = Graph::load(&transaction, today()).map_err(Error::from)?;
            let mut current = this.graph.write().unwrap_or_else(PoisonError::into_inner);
            transaction.commit().map_err(Error::from)?;
            *current = Arc::new(new);
            Ok(result)
        })
        .await
    }
}

/// The same graph, or a new one if it's from another day: conditions like `after:30d`, and
/// the date of what is added, depend on it.
fn of_today(db: &Transaction, graph: &Arc<Graph>) -> Result<Arc<Graph>, Error> {
    if graph.today == today() {
        Ok(graph.clone())
    } else {
        Ok(Arc::new(Graph::load(db, today())?))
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
