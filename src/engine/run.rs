//! Runs the queries, in one of two ways:
//!
//! - Usually, they are all in the same SQL query: [`Search::at_once`].
//! - SQLite refuses loops, when a query depends on its own results. Then, we run
//!   each query many times, and keep their results in temporary tables until
//!   nothing changes: [`Search::in_rounds`]. This also works without a loop, but is
//!   slower.

use std::collections::BTreeSet;

use jiff::civil::Date;
use rusqlite::{Result, Transaction, params_from_iter, types::Value};

use super::{
    Answer,
    queries::{Queries, SEARCH},
    sql::Sql,
};
use crate::model::Id;

/// All that is needed to run a search.
pub struct Search<'a> {
    pub db: &'a Transaction<'a>,
    /// For conditions like `after:30d`.
    pub today: Date,
    pub queries: &'a Queries,
}

/// Where a formula finds the results of the queries it depends on.
#[derive(Clone, Copy)]
pub enum Source {
    /// In the same SQL query, for [`Search::at_once`].
    SameQuery,
    /// In the table `certain`, for [`Search::in_rounds`]: what is a result for sure.
    Certain,
    /// In the table `possible`, also for [`Search::in_rounds`]: all that may be a
    /// result.
    Possible,
}

impl Source {
    /// What to use inside a `not`. When looking for what is certain, we can only
    /// exclude an object if it's not even possible, and the other way around.
    pub fn inside_not(self) -> Self {
        match self {
            Self::SameQuery => Self::SameQuery,
            Self::Certain => Self::Possible,
            Self::Possible => Self::Certain,
        }
    }

    /// Selects the results of a query.
    pub fn results(self, query: Id) -> String {
        match self {
            Self::SameQuery => format!("SELECT id FROM results{query}"),
            Self::Certain => format!("SELECT id FROM certain WHERE query = {query}"),
            Self::Possible => format!("SELECT id FROM possible WHERE query = {query}"),
        }
    }

    /// A table with the columns `query` and `id`, which contains at least the results
    /// of these queries.
    pub fn results_of(self, queries: &BTreeSet<Id>) -> String {
        match self {
            Self::SameQuery => {
                let parts = queries
                    .iter()
                    .map(|q| format!("SELECT {q} AS query, id FROM results{q}"));
                format!("({})", parts.collect::<Vec<_>>().join(" UNION ALL "))
            }
            Self::Certain => "certain".to_owned(),
            Self::Possible => "possible".to_owned(),
        }
    }
}

impl Search<'_> {
    pub fn run(&self) -> Result<Answer> {
        // SQLite refuses a `UNION` of more than 500 parts, and `at_once` makes one
        // part for each open query that `under:` may meet.
        if self.queries.may_loop() || self.queries.most_met() > 400 {
            self.in_rounds()
        } else {
            self.at_once()
        }
    }

    fn at_once(&self) -> Result<Answer> {
        let mut sql = Sql::new(self);
        for (id, query) in self.queries.iter() {
            let select = sql.select(query, Source::SameQuery)?;
            sql.definitions
                .push(format!("results{id}(id) AS MATERIALIZED ({select})"));
        }
        let text = sql.finish(&Source::SameQuery.results(SEARCH));
        Ok(Answer {
            results: self.ids(&text, sql.params)?,
            undecided: vec![],
        })
    }

    /// Runs each query many times, starting from nothing being certain:
    ///
    /// 1. find what is possible, by excluding only what is certain;
    /// 2. find what is certain, by excluding all that is possible.
    ///
    /// Each round, more is certain and less is possible, until nothing changes. The
    /// difference is then undecided, like the results of `foo := not under:foo`.
    ///
    /// This is the *alternating fixpoint*, for the well-founded semantics.
    fn in_rounds(&self) -> Result<Answer> {
        // Temporary tables are private to the connection, and SQLite moves them to
        // the disk if they become large.
        for table in ["certain", "possible"] {
            self.db.execute_batch(&format!(
                "CREATE TEMP TABLE IF NOT EXISTS {table} (
                   query INTEGER, id INTEGER, PRIMARY KEY (query, id)
                 ) WITHOUT ROWID;
                 DELETE FROM {table};"
            ))?;
        }
        let count = |table| -> Result<i64> {
            let sql = format!("SELECT count(*) FROM {table}");
            self.db.query_row(&sql, [], |row| row.get(0))
        };
        loop {
            let before = count("certain")?;
            // Excluding more than before leaves less, so start again from nothing.
            self.db.execute("DELETE FROM possible", [])?;
            self.add_results(Source::Possible)?;
            // Excluding less than before leaves more, so what is certain remains so.
            self.add_results(Source::Certain)?;
            let certain = count("certain")?;
            // What is certain is also possible, so comparing the sizes is enough.
            if certain == before || certain == count("possible")? {
                break;
            }
        }
        let certain = Source::Certain.results(SEARCH);
        let possible = Source::Possible.results(SEARCH);
        Ok(Answer {
            results: self.ids(&certain, vec![])?,
            undecided: self.ids(&format!("{possible} EXCEPT {certain}"), vec![])?,
        })
    }

    /// Runs all the queries and stores their results in the table of `source`, again
    /// and again until there is no new one. What is used inside `not` doesn't change
    /// meanwhile, so results are only ever added, and this ends.
    fn add_results(&self, source: Source) -> Result<()> {
        let table = match source {
            Source::Possible => "possible",
            _ => "certain",
        };
        let mut statements = Vec::new();
        for (id, query) in self.queries.iter() {
            let mut sql = Sql::new(self);
            let select = sql.select(query, source)?;
            let insert = format!("INSERT OR IGNORE INTO {table} SELECT {id}, id FROM ({select})");
            statements.push((self.db.prepare(&sql.finish(&insert))?, sql.params));
        }
        loop {
            let mut added = 0;
            for (statement, params) in &mut statements {
                added += statement.execute(params_from_iter(&*params))?;
            }
            if added == 0 {
                return Ok(());
            }
        }
    }

    /// Runs an SQL query that returns ids, and sorts them.
    fn ids(&self, sql: &str, params: Vec<Value>) -> Result<Vec<Id>> {
        self.db
            .prepare(&format!("{sql} ORDER BY id"))?
            .query_map(params_from_iter(params), |row| row.get(0))?
            .collect()
    }
}
