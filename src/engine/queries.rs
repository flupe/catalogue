//! The saved queries that a search may depend on.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension, Result};

use crate::{
    formula::{Condition, Expr, Formula},
    model::{Id, Kind, Person},
    store,
};

/// The search is treated like the saved queries, with an id that none has.
pub const SEARCH: Id = 0;

/// A formula to run, with the rights of someone: a saved query, or the search.
pub struct Query {
    /// Everyone that its owner counts as.
    pub identities: Vec<Person>,
    pub formula: Formula,
    /// The tags and queries in the formula.
    mentions: BTreeSet<Id>,
    /// For each `under:X` in the formula, the open queries that it may meet.
    meets: BTreeMap<Id, BTreeSet<Id>>,
}

impl Query {
    fn new(db: &Connection, open: &OpenQueries, owner: &Person, formula: Formula) -> Result<Self> {
        let (mut mentions, mut unders) = (BTreeSet::new(), BTreeSet::new());
        formula.for_each(&mut |condition| {
            if let Condition::Under(id) | Condition::Child(id) = condition {
                mentions.insert(*id);
            }
            if let Condition::Under(id) = condition {
                unders.insert(*id);
            }
        });
        let meets = unders
            .into_iter()
            .map(|id| Ok((id, open.met_under(db, id)?)));
        Ok(Self {
            identities: store::identities(db, owner)?,
            meets: meets.collect::<Result<_>>()?,
            formula,
            mentions,
        })
    }

    /// The open queries that `under:start` may meet, if it's in the formula.
    pub fn met_under(&self, start: Id) -> &BTreeSet<Id> {
        &self.meets[&start]
    }

    /// Everything that its results may depend on.
    fn needs(&self) -> BTreeSet<Id> {
        let met = self.meets.values().flatten();
        self.mentions.iter().chain(met).copied().collect()
    }
}

/// The owner and formula of a saved query, or `None` if this is something else.
fn saved(db: &Connection, id: Id) -> Result<Option<(Person, Formula)>> {
    db.prepare_cached("SELECT owner, formula FROM object WHERE id = ? AND kind = 'query'")?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
}

/// Where the open queries are, to know which ones `under:` may meet.
struct OpenQueries {
    /// All of them, and whether each one can only return bookmarks.
    only_bookmarks: BTreeMap<Id, bool>,
    /// Those inside each tag, at any depth, by following only the taggings.
    inside: BTreeMap<Id, BTreeSet<Id>>,
}

impl OpenQueries {
    fn load(db: &Connection) -> Result<Self> {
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
    fn met_under(&self, db: &Connection, start: Id) -> Result<BTreeSet<Id>> {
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

/// The search and the saved queries it may depend on, by id. None is malformed.
pub struct Queries(BTreeMap<Id, Query>);

impl Queries {
    /// `None` if the search is malformed.
    pub fn load(db: &Connection, person: &Person, formula: &Formula) -> Result<Option<Self>> {
        let open = OpenQueries::load(db)?;
        let mut queries = BTreeMap::new();
        let mut to_add = vec![(SEARCH, Query::new(db, &open, person, formula.clone())?)];
        while let Some((id, query)) = to_add.pop() {
            for needed in query.needs() {
                if !queries.contains_key(&needed)
                    && let Some((owner, formula)) = saved(db, needed)?
                {
                    to_add.push((needed, Query::new(db, &open, &owner, formula)?));
                }
            }
            queries.insert(id, query);
        }

        let malformed = malformed(db, &queries)?;
        queries.retain(|id, _| !malformed.contains(id));
        for query in queries.values_mut() {
            for met in query.meets.values_mut() {
                met.retain(|id| !malformed.contains(id));
            }
        }
        Ok(queries.contains_key(&SEARCH).then_some(Self(queries)))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &Query)> {
        self.0.iter().map(|(&id, query)| (id, query))
    }

    /// The largest number of open queries that a single `under:` may meet.
    pub fn most_met(&self) -> usize {
        let met = self.0.values().flat_map(|query| query.meets.values());
        met.map(BTreeSet::len).max().unwrap_or(0)
    }

    pub fn contains(&self, id: Id) -> bool {
        self.0.contains_key(&id)
    }

    /// Could a query depend on its own results? This can say yes by excess of
    /// caution, but never no by mistake.
    pub fn may_loop(&self) -> bool {
        let mut remaining: BTreeMap<Id, BTreeSet<Id>> =
            self.iter().map(|(id, query)| (id, query.needs())).collect();
        // Remove those that don't need another one, until there are only loops left.
        loop {
            let ids: BTreeSet<Id> = remaining.keys().copied().collect();
            remaining.retain(|_, needs| !needs.is_disjoint(&ids));
            if remaining.len() == ids.len() {
                return !ids.is_empty();
            }
        }
    }
}

/// The queries that mention something their owner can't read, and those that
/// mention a malformed one.
fn malformed(db: &Connection, queries: &BTreeMap<Id, Query>) -> Result<BTreeSet<Id>> {
    let mut malformed = BTreeSet::new();
    for (&id, query) in queries {
        for &mentioned in &query.mentions {
            if !store::can_read(db, &query.identities, mentioned)? {
                malformed.insert(id);
            }
        }
    }
    loop {
        let before = malformed.len();
        for (&id, query) in queries {
            if !query.mentions.is_disjoint(&malformed) {
                malformed.insert(id);
            }
        }
        if malformed.len() == before {
            return Ok(malformed);
        }
    }
}
