//! Using the database, which blocks, from requests, which must not.

use rusqlite::{Transaction, TransactionBehavior};

use crate::{error::Error, store::Pool};

/// The database. Requests can read it at the same time, but SQLite only lets one
/// write at a time.
#[derive(Clone, Debug)]
pub struct Database(Pool);

impl Database {
    pub fn new(pool: Pool) -> Self {
        Self(pool)
    }

    /// Runs `f` with everything in the same state.
    pub async fn read<T, E>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        self.run(TransactionBehavior::Deferred, f).await
    }

    /// Runs `f`, and cancels all its changes if it fails.
    pub async fn write<T, E>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        // Waits for the other writes from the start, rather than failing in the middle.
        self.run(TransactionBehavior::Immediate, f).await
    }

    /// This happens in a separate thread, to let the server answer other requests.
    async fn run<T, E>(
        &self,
        behavior: TransactionBehavior,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<Error> + Send + 'static,
    {
        let pool = self.0.clone();
        let work = move || {
            // Waits if all the connections are in use.
            let mut db = pool.get().map_err(Error::from)?;
            let transaction = db
                .transaction_with_behavior(behavior)
                .map_err(Error::from)?;
            let result = f(&transaction)?;
            transaction.commit().map_err(Error::from)?;
            Ok(result)
        };
        match tokio::task::spawn_blocking(work).await {
            Ok(result) => result,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    }
}
