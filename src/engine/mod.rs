//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first.
//!
//! A search goes through three files:
//!
//! 1. `queries.rs` loads the saved queries that the search may depend on;
//! 2. `sql.rs` translates their formulas to SQL;
//! 3. `run.rs` runs them, all at once if possible, or else in several rounds.

mod queries;
mod run;
mod sql;
#[cfg(test)]
mod tests;

use jiff::civil::Date;
use rusqlite::Transaction;

use crate::{
    formula::Formula,
    model::{Id, Person},
};
use queries::Queries;
use run::Search;

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

/// Why a search has no answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The formula mentions something that doesn't exist, that the person can't
    /// read, or that is itself malformed.
    #[error("this mentions something that doesn't exist, or a broken query")]
    Malformed,
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

/// What satisfies a formula, among what `person` can read.
///
/// This makes several requests to the database. They are in a transaction, so that
/// they all see it in the same state.
pub fn search(
    db: &Transaction,
    today: Date,
    person: &Person,
    formula: &Formula,
) -> Result<Answer, Error> {
    let queries = Queries::load(db, person, formula)?.ok_or(Error::Malformed)?;
    let search = Search {
        db,
        today,
        queries: &queries,
    };
    Ok(search.run()?)
}
