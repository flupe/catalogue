//! Translates formulas to SQL.
//!
//! For example, when `movies` has the id 12, `kind:tag and under:movies` becomes:
//!
//! ```sql
//! WITH RECURSIVE under0(id) AS (
//!   SELECT target FROM tagging WHERE tag = 12
//!   UNION SELECT target FROM under0 JOIN tagging ON tag = under0.id ...
//! )
//! SELECT id FROM object
//! WHERE <readable> AND (kind = 'tag' AND id IN (SELECT id FROM under0))
//! ```

use std::collections::BTreeSet;

use rusqlite::{Result, types::Value};

use super::{Search, queries::Query};
use crate::{
    formula::{Condition, Expr, Formula},
    model::{Id, Person},
    store,
};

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

/// An SQL query being written. Its functions return pieces of SQL, and add what
/// these need to the fields.
///
/// All that comes from users must go through [`Sql::param`]. Only numbers are
/// written directly in the text.
pub struct Sql<'a> {
    search: &'a Search<'a>,
    /// The `name(id) AS (SELECT ...)` to put at the start.
    pub definitions: Vec<String>,
    pub params: Vec<Value>,
}

impl<'a> Sql<'a> {
    pub fn new(search: &'a Search) -> Self {
        Self {
            search,
            definitions: vec![],
            params: vec![],
        }
    }

    /// The full text, with the definitions before `body`.
    pub fn finish(&self, body: &str) -> String {
        if self.definitions.is_empty() {
            return body.to_owned();
        }
        format!("WITH RECURSIVE {}\n{body}", self.definitions.join(",\n"))
    }

    /// Selects the results of `query`.
    pub fn select(&mut self, query: &Query, source: Source) -> Result<String> {
        let readable = self.readable(&query.identities);
        let formula = self.formula(query, &query.formula, source)?;
        Ok(format!(
            "SELECT id FROM object WHERE {readable} AND {formula}{}",
            self.among("object.id")
        ))
    }

    /// Refers to a value, which is given to SQLite separately from the text.
    fn param(&mut self, value: impl Into<Value>) -> String {
        self.params.push(value.into());
        format!("?{}", self.params.len())
    }

    // The next three return a condition on a row of `object`.

    fn readable(&mut self, identities: &[Person]) -> String {
        let persons = identities.iter().map(|p| self.param(p.to_string()));
        store::readable(&persons.collect::<Vec<_>>())
    }

    /// `formula` is the one of `query`, or a part of it.
    fn formula(&mut self, query: &Query, formula: &Formula, source: Source) -> Result<String> {
        let mut sql = |part, source| self.formula(query, part, source);
        Ok(match formula {
            Expr::Not(a) => format!("NOT {}", sql(a, source.inside_not())?),
            Expr::And(a, b) => format!("({} AND {})", sql(a, source)?, sql(b, source)?),
            Expr::Or(a, b) => format!("({} OR {})", sql(a, source)?, sql(b, source)?),
            Expr::Is(condition) => self.condition(query, condition, source)?,
        })
    }

    // These are never NULL, so that `NOT` always gives the opposite.
    fn condition(&mut self, query: &Query, is: &Condition, source: Source) -> Result<String> {
        let today = self.search.today;
        let (column, value) = match is {
            Condition::Kind(kind) => ("kind =", kind.to_string()),
            Condition::Before(when) => ("created <", when.date(today).to_string()),
            Condition::After(when) => ("created >", when.date(today).to_string()),
            Condition::CreatedBy(user) => ("creator =", user.clone()),
            Condition::OwnedBy(person) => ("owner =", person.to_string()),
            Condition::ReadableBy(person) => {
                return Ok(self.readable(&store::identities(self.search.db, person)?));
            }
            Condition::Url(prefix) => {
                let host = self.param(prefix.host.clone());
                let path = self.param(prefix.path.clone());
                return Ok(format!("url_matches({host}, {path}, object.url)"));
            }
            Condition::Child(id) => {
                return Ok(format!("object.id IN ({})", self.children(*id, source)));
            }
            Condition::Under(id) => {
                let name = self.under(query, *id, source);
                return Ok(format!("object.id IN (SELECT id FROM {name})"));
            }
        };
        Ok(format!("object.{column} {}", self.param(value)))
    }

    /// What to add to a condition, to only consider the objects of [`Search::among`].
    fn among(&self, id: &str) -> String {
        let among = self.search.among.as_ref();
        among.map_or(String::new(), |ids| format!(" AND {id} IN ({ids})"))
    }

    /// Selects what a tag or query directly contains.
    fn children(&self, id: Id, source: Source) -> String {
        if self.search.queries.contains(id) {
            source.results(id)
        } else {
            let among = self.among("target");
            format!("SELECT target FROM tagging WHERE tag = {id}{among}")
        }
    }

    /// Defines what is under `start` for the owner of `query`, and returns its name.
    ///
    /// SQLite runs a recursive definition until it finds no new row, and `UNION`
    /// ignores the ones already found. So tags that contain each other are fine.
    ///
    /// The order matters for speed, and `CROSS JOIN` makes SQLite keep it: from what
    /// was just found, to what it contains. The results of open queries are only
    /// read for the open queries. Otherwise, it can be hundreds of times slower.
    fn under(&mut self, query: &Query, start: Id, source: Source) -> String {
        let name = format!("under{}", self.definitions.len());
        let children = self.children(start, source);
        // Tags and queries are only opened if the person can read them.
        let readable = self.readable(&query.identities);
        let mut parts = vec![
            children,
            format!(
                "SELECT tagging.target FROM {name} CROSS JOIN object USING (id) \
                 CROSS JOIN tagging ON tagging.tag = object.id WHERE {readable}{}",
                self.among("tagging.target")
            ),
        ];
        let met = query.met_under(start);
        if !met.is_empty() {
            let ids: Vec<_> = met.iter().map(Id::to_string).collect();
            parts.push(format!(
                "SELECT result.id FROM {name} CROSS JOIN object USING (id) \
                 CROSS JOIN {} AS result ON result.query = object.id \
                 WHERE {name}.id IN ({}) AND {readable}",
                source.results_of(met),
                ids.join(", "),
            ));
        }
        self.definitions
            .push(format!("{name}(id) AS ({})", parts.join("\n  UNION ")));
        name
    }
}
