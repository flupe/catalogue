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

use std::collections::BTreeSet;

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
    /// If there are any, the only objects to consider, as a list in SQL.
    among: Option<String>,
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
    run(db, today, person, formula, None)
}

/// The same as [`search`], but only finds the results that are in `among`. This is much
/// faster if there are few.
///
/// It must also contain all that may be above them: [`all_above`] does this. Whether
/// something is a result never depends on the rest of the catalogue, so the rest is
/// ignored from the start, including for the other queries.
pub fn search_among(
    db: &Transaction,
    today: Date,
    person: &Person,
    formula: &Formula,
    among: &BTreeSet<Id>,
) -> Result<Option<Answer>> {
    let among: Vec<_> = among.iter().map(Id::to_string).collect();
    run(db, today, person, formula, Some(among.join(", ")))
}

/// An object, and all the tags and open queries that may contain it, at any depth. There
/// can be too many, but none is missing.
pub fn all_above(db: &Transaction, id: Id) -> Result<BTreeSet<Id>> {
    // Any open query could contain anything.
    db.prepare_cached(
        "WITH RECURSIVE above(id) AS (
           SELECT ? UNION SELECT id FROM object WHERE open AND trashed IS NULL
           UNION SELECT tag FROM above CROSS JOIN tagging ON target = above.id
         ) SELECT id FROM above",
    )?
    .query_map([id], |row| row.get(0))?
    .collect()
}

fn run(
    db: &Transaction,
    today: Date,
    person: &Person,
    formula: &Formula,
    among: Option<String>,
) -> Result<Option<Answer>> {
    let Some(queries) = Queries::load(db, person, formula)? else {
        return Ok(None);
    };
    let search = Search {
        db,
        today,
        queries: &queries,
        among,
    };
    search.run().map(Some)
}
