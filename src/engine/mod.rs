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

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use roaring::RoaringTreemap;
use url::Url;

use crate::{
    model::{Id, Key, Person},
    store::Entry,
};
use results::Results;
pub use view::View;

/// A set of objects, which is compact and quick to combine with others. It contains their
/// [`Id`] as `u64`.
type Set = RoaringTreemap;

/// The objects and their links. Only the descriptions aren't there.
///
/// It never changes: another one is loaded when the catalogue does.
#[derive(Debug)]
pub struct Graph {
    /// For conditions like `after:30d`.
    pub today: Date,
    objects: BTreeMap<Id, Entry>,
    /// What was deleted, starting with the last one. For the rest, it doesn't exist.
    trash: Vec<Entry>,
    /// The tags and queries, by owner and name.
    named: HashMap<Person, HashMap<Key, Id>>,
    /// The bookmarks with each address.
    addresses: HashMap<Url, Vec<Id>>,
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
