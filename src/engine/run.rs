//! Runs the queries, in one of two ways:
//!
//! - Usually, they are all in the same SQL query: [`Search::at_once`].
//! - SQLite refuses loops, when a query depends on its own results. Then, we run
//!   each query many times, and keep their results in temporary tables until
//!   nothing changes: [`Search::in_rounds`]. This also works without a loop, but is
//!   slower.

use rusqlite::{Result, params_from_iter, types::Value};

use super::{
    Answer, Search,
    queries::SEARCH,
    sql::{Source, Sql},
};
use crate::model::Id;

/// How many open queries a single `under:` can meet in [`Search::at_once`]. Each one
/// makes a part of a `UNION`, and SQLite refuses more than 500 of them.
const MAX_MET: usize = 400;

impl Search<'_> {
    pub fn run(&self) -> Result<Answer> {
        if self.queries.may_loop() || self.queries.most_met() > MAX_MET {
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
            self.add_results("possible", Source::Possible)?;
            // Excluding less than before leaves more, so what is certain remains so.
            self.add_results("certain", Source::Certain)?;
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
    fn add_results(&self, table: &str, source: Source) -> Result<()> {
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
