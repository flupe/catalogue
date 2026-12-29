//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first, and the way they are applied in docs/engine.md.
//!
//! Nothing here uses the database, except to load the [`Graph`]: all that formulas can
//! ask about the catalogue, kept in memory.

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
    formula::Formula,
    model::{Id, Kind, Person},
};
use results::Results;
use view::View;

/// A set of objects, which is compact and quick to combine with others. It contains their
/// [`Id`] as `u64`.
type Set = RoaringTreemap;

/// The objects and their links, without what formulas can't ask about, like titles. What
/// is in the trash isn't there.
///
/// It never changes: another one is loaded when the catalogue does.
#[derive(Debug)]
pub struct Graph {
    /// For conditions like `after:30d`.
    pub today: Date,
    nodes: BTreeMap<Id, Node>,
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

/// What formulas can ask about an object.
#[derive(Debug)]
struct Node {
    kind: Kind,
    /// Only for bookmarks.
    url: Option<Url>,
    /// Only for queries.
    formula: Option<Formula>,
    creator: String,
    created: Date,
    owner: Person,
    readers: Vec<Person>,
}

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

impl Graph {
    /// What satisfies a formula, among what `person` can read. Returns `None` if the
    /// formula is malformed: it mentions something that doesn't exist, that the person
    /// can't read, or that is itself malformed.
    pub fn search(&self, person: &Person, formula: &Formula) -> Option<Answer> {
        let view = View::new(self, person);
        if !view.is_well_formed(formula, &self.certain) {
            return None;
        }
        let certain = view.satisfying(formula, &self.certain, &self.possible);
        let possible = view.satisfying(formula, &self.possible, &self.certain);
        Some(Answer {
            undecided: ids(&(&possible - &certain)),
            results: ids(&certain),
        })
    }

    /// Is this object in the results of a saved query, for its owner?
    pub fn is_result(&self, id: Id, query: Id) -> bool {
        let results = self.certain.get(&query);
        results.is_some_and(|results| results.contains(id as u64))
    }
}

/// Starts with the smallest.
fn ids(set: &Set) -> Vec<Id> {
    set.iter().map(|id| id as Id).collect()
}
