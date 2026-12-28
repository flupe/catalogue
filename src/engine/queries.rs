//! The saved queries that a search may depend on.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension, Result};

use crate::{
    formula::{Condition, Formula},
    model::{Id, Person},
    store,
};

/// The search is treated like the saved queries, with an id that none has.
pub const SEARCH: Id = 0;

/// A formula to run, with the rights of someone: a saved query, or the search.
pub struct Query {
    /// Everyone that its owner counts as.
    pub identities: Vec<Person>,
    pub formula: Formula,
    /// Does `under:` add its results to the tags it's under?
    open: bool,
    /// The tags and queries in the formula.
    mentions: BTreeSet<Id>,
    uses_under: bool,
}

impl Query {
    fn new(db: &Connection, owner: &Person, formula: Formula, open: bool) -> Result<Self> {
        let (mut mentions, mut uses_under) = (BTreeSet::new(), false);
        formula.for_each(&mut |condition| {
            if let Condition::Under(id) | Condition::Child(id) = condition {
                mentions.insert(*id);
            }
            uses_under |= matches!(condition, Condition::Under(_));
        });
        Ok(Self {
            identities: store::identities(db, owner)?,
            formula,
            open,
            mentions,
            uses_under,
        })
    }

    /// `None` if this isn't a query.
    fn load(db: &Connection, id: Id) -> Result<Option<Self>> {
        db.prepare_cached(
            "SELECT owner, formula, open FROM object WHERE id = ? AND kind = 'query'",
        )?
        .query_row([id], |row| {
            Self::new(db, &row.get(0)?, row.get(1)?, row.get(2)?)
        })
        .optional()
    }

    /// Everything that its results may depend on. We don't know which open queries
    /// `under:` will meet, so we suppose that it's all of them.
    fn needs(&self, open: &BTreeSet<Id>) -> BTreeSet<Id> {
        if self.uses_under {
            &self.mentions | open
        } else {
            self.mentions.clone()
        }
    }
}

/// The search and the saved queries it may depend on, by id. None is malformed.
pub struct Queries(BTreeMap<Id, Query>);

impl Queries {
    /// `None` if the search is malformed.
    pub fn load(db: &Connection, person: &Person, formula: &Formula) -> Result<Option<Self>> {
        let open: BTreeSet<Id> = db
            .prepare_cached("SELECT id FROM object WHERE open AND trashed IS NULL")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_>>()?;

        let mut queries = BTreeMap::new();
        let mut to_add = vec![(SEARCH, Query::new(db, person, formula.clone(), false)?)];
        while let Some((id, query)) = to_add.pop() {
            for needed in query.needs(&open) {
                if !queries.contains_key(&needed)
                    && let Some(query) = Query::load(db, needed)?
                {
                    to_add.push((needed, query));
                }
            }
            queries.insert(id, query);
        }

        let malformed = malformed(db, &queries)?;
        queries.retain(|id, _| !malformed.contains(id));
        Ok(queries.contains_key(&SEARCH).then_some(Self(queries)))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &Query)> {
        self.0.iter().map(|(&id, query)| (id, query))
    }

    pub fn contains(&self, id: Id) -> bool {
        self.0.contains_key(&id)
    }

    /// The ids of the open queries.
    pub fn open(&self) -> BTreeSet<Id> {
        self.iter()
            .filter(|(_, q)| q.open)
            .map(|(id, _)| id)
            .collect()
    }

    /// Could a query depend on its own results? This can say yes by excess of
    /// caution, but never no by mistake.
    pub fn may_loop(&self) -> bool {
        let open = self.open();
        let mut remaining: BTreeMap<Id, BTreeSet<Id>> =
            self.iter().map(|(id, q)| (id, q.needs(&open))).collect();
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
