//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first.
//!
//! A search has three steps:
//!
//! 1. `queries.rs` loads the saved queries that the search may depend on, with the
//!    help of `open_queries.rs`;
//! 2. `sql.rs` translates their formulas to SQL;
//! 3. `run.rs` runs them, all at once if possible, or else in several rounds.

mod open_queries;
mod queries;
mod run;
mod sql;
#[cfg(test)]
mod tests;

use jiff::civil::Date;
use rusqlite::{Result, Transaction};

use crate::{
    formula::Formula,
    model::{Id, Person},
};
use queries::Queries;

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

/// All that is needed to run a search.
struct Search<'a> {
    db: &'a Transaction<'a>,
    /// For conditions like `after:30d`.
    today: Date,
    queries: &'a Queries,
}

/// What satisfies a formula, among what `person` can read. Returns `None` if the
/// formula is malformed: it mentions something that doesn't exist, that the person
/// can't read, or that is itself malformed.
///
/// This makes several requests to the database. They are in a transaction, so that
/// they all see it in the same state.
pub fn search(
    db: &Transaction,
    today: Date,
    person: &Person,
    formula: &Formula,
) -> Result<Option<Answer>> {
    let Some(queries) = Queries::load(db, person, formula)? else {
        return Ok(None);
    };
    let search = Search {
        db,
        today,
        queries: &queries,
    };
    search.run().map(Some)
}
