//! Where the open queries are.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, Result};

use super::queries::saved;
use crate::{
    formula::{Condition, Expr, Formula},
    model::{Id, Kind},
};

/// The open queries, to know which ones `under:` may meet.
pub struct OpenQueries {
    /// All of them, and whether each one can only return bookmarks.
    only_bookmarks: BTreeMap<Id, bool>,
    /// Those inside each tag, at any depth, by following only the taggings.
    inside: BTreeMap<Id, BTreeSet<Id>>,
}

impl OpenQueries {
    pub fn load(db: &Connection) -> Result<Self> {
        let only_bookmarks = db
            .prepare_cached("SELECT id, formula FROM object WHERE open AND trashed IS NULL")?
            .query_map([], |row| Ok((row.get(0)?, only_bookmarks(&row.get(1)?))))?
            .collect::<Result<_>>()?;
        // From each open query, go up through the tags. There are far fewer of them
        // than if we went down from a tag.
        let mut above = db.prepare_cached(
            "WITH RECURSIVE above(query, tag) AS (
               SELECT id, tag FROM object CROSS JOIN tagging ON target = id
                 WHERE open AND trashed IS NULL
               UNION SELECT query, tagging.tag FROM above CROSS JOIN tagging ON target = above.tag
             ) SELECT tag, query FROM above",
        )?;
        let mut inside: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
        for row in above.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (tag, query) = row?;
            inside.entry(tag).or_default().insert(query);
        }
        Ok(Self {
            only_bookmarks,
            inside,
        })
    }

    /// The open queries that `under:start` may meet. There can be too many, but none
    /// is missing.
    pub fn met_under(&self, db: &Connection, start: Id) -> Result<BTreeSet<Id>> {
        let none = BTreeSet::new();
        let (met, only_bookmarks) = match saved(db, start)? {
            Some((_, formula)) => (&none, only_bookmarks(&formula)),
            None => {
                let met = self.inside.get(&start).unwrap_or(&none);
                (met, met.iter().all(|id| self.only_bookmarks[id]))
            }
        };
        Ok(if only_bookmarks {
            // Bookmarks contain nothing, so there is nothing more to open.
            met.clone()
        } else {
            // Their results could be any tag or query, which could contain any other.
            self.only_bookmarks.keys().copied().collect()
        })
    }
}

/// Is it certain that this formula only matches bookmarks? For example, with
/// `kind:bookmark and ...`.
fn only_bookmarks(formula: &Formula) -> bool {
    match formula {
        Expr::Is(condition) => matches!(
            condition,
            Condition::Kind(Kind::Bookmark) | Condition::Url(_)
        ),
        Expr::And(a, b) => only_bookmarks(a) || only_bookmarks(b),
        Expr::Or(a, b) => only_bookmarks(a) && only_bookmarks(b),
        Expr::Not(_) => false,
    }
}
