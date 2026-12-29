//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first, and the way they are applied in docs/engine.md.
//!
//! Nothing here uses the database, except to load the [`Graph`]: the catalogue, kept in
//! memory.

mod load;
mod results;
#[cfg(test)]
mod tests;
mod view;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::civil::Date;
use roaring::RoaringTreemap;
use url::Url;

use crate::{
    formula::Property,
    model::{Id, Key, Kind, Person},
    store::{Entry, Saved},
};
use results::Results;
pub use view::View;

/// A set of objects, which is compact and quick to combine with others. It contains their
/// [`Id`] as `u64`.
type Set = RoaringTreemap;

/// The objects and their links. Only the descriptions aren't there.
///
/// The indexes don't contain what is in the trash, except for `tagged`.
#[derive(Debug, PartialEq)]
pub struct Graph {
    /// For conditions like `after:30d`.
    pub today: Date,
    objects: BTreeMap<Id, Entry>,
    /// What was deleted. For the rest, it doesn't exist.
    trash: BTreeMap<Id, Saved>,
    /// The tags and queries, by owner and name.
    named: HashMap<Person, HashMap<Key, Id>>,
    /// The objects with each property. Only [`Property::Kind`], `CreatedBy`, `OwnedBy`
    /// and `ReadableBy`, which here doesn't include the groups of the person.
    having: HashMap<Property, Set>,
    /// The objects by date.
    dates: BTreeSet<(Date, Id)>,
    /// The bookmarks by address.
    addresses: BTreeSet<(Url, Id)>,
    /// The bookmarks of each domain.
    hosts: HashMap<String, Set>,
    /// What is tagged with each tag.
    tagged: HashMap<Id, Set>,
    /// What `under:` opens when it meets it: the tags and the open queries.
    opened: Set,
    /// Those of each user, whose name is without `~`.
    groups: HashMap<String, Vec<Person>>,
    /// The results of the saved queries, which depend on their owner, and not on who
    /// is looking. The malformed ones are absent.
    certain: Results,
    /// The same, with the undecided objects.
    possible: Results,
}

impl Graph {
    pub fn count(&self, kind: Kind) -> usize {
        let objects = self.having.get(&Property::Kind(kind));
        objects.map_or(0, |objects| objects.len() as usize)
    }

    pub fn count_trash(&self) -> usize {
        self.trash.len()
    }

    fn empty(today: Date) -> Self {
        Self {
            today,
            objects: BTreeMap::new(),
            trash: BTreeMap::new(),
            named: HashMap::new(),
            having: HashMap::new(),
            dates: BTreeSet::new(),
            addresses: BTreeSet::new(),
            hosts: HashMap::new(),
            tagged: HashMap::new(),
            opened: Set::new(),
            groups: HashMap::new(),
            certain: Results::new(),
            possible: Results::new(),
        }
    }
}

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

/// Starts with the smallest.
fn ids(set: &Set) -> Vec<Id> {
    set.iter().map(|id| id as Id).collect()
}
