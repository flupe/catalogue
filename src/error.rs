//! The errors that a page or a change can have.

/// Why something can't be shown or changed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// It doesn't exist, or the person can't see or change it.
    #[error("not found")]
    NotFound,
    /// The message is for the person who tried.
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    /// All the connections to the database are in use.
    #[error("no free connection to the database: {0}")]
    Busy(#[from] r2d2::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
