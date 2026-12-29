//! What satisfies a formula, for someone.

use super::{Graph, Set, ids, results::Results};
use crate::{
    formula::{Condition, Expr, Formula},
    model::{Content, Id, Kind, Object, Person},
    store,
};

/// The catalogue from the point of view of someone.
pub struct View<'a> {
    graph: &'a Graph,
    /// All that they can read.
    visible: Set,
}

impl<'a> View<'a> {
    pub fn new(graph: &'a Graph, person: &Person) -> Self {
        let identities = graph.identities(person);
        Self {
            graph,
            visible: graph.all(|object| object.is_readable(&identities)),
        }
    }

    /// Does this formula only mention what this person can read, and no malformed query?
    /// `results` contains the other queries.
    pub fn is_well_formed(&self, formula: &Formula, results: &Results) -> bool {
        formula.mentions().iter().all(|id| {
            self.visible.contains(*id as u64)
                && (self.graph.objects[id].object.kind() != Kind::Query || results.contains_key(id))
        })
    }

    /// The visible objects that satisfy a formula, given the results of the saved
    /// queries.
    ///
    /// `inside_not` are the results to use inside a `not`. When looking for what is
    /// certain, we can only exclude an object if it's not even possible, and the other
    /// way around.
    pub fn satisfying(&self, formula: &Formula, results: &Results, inside_not: &Results) -> Set {
        let satisfying = |part| self.satisfying(part, results, inside_not);
        match formula {
            Expr::Not(a) => &self.visible - &self.satisfying(a, inside_not, results),
            Expr::And(a, b) => &satisfying(a) & &satisfying(b),
            Expr::Or(a, b) => &satisfying(a) | &satisfying(b),
            Expr::Is(Condition::Child(id)) => self.children(*id, results),
            Expr::Is(Condition::Under(id)) => self.under(*id, results),
            Expr::Is(condition) => &self.visible & &self.matching(condition),
        }
    }

    /// What a tag or query directly contains.
    fn children(&self, id: Id, results: &Results) -> Set {
        // Only one of them can exist.
        let children = self.graph.tagged.get(&id).or_else(|| results.get(&id));
        children.map_or(Set::new(), |children| &self.visible & children)
    }

    /// What a tag or query contains, at any depth.
    fn under(&self, start: Id, results: &Results) -> Set {
        let mut found = Set::new();
        let mut to_open = vec![start];
        while let Some(id) = to_open.pop() {
            // Tags can contain each other, so only open what is new.
            let new = &self.children(id, results) - &found;
            to_open.extend(ids(&(&new & &self.graph.opened)));
            found |= new;
        }
        found
    }

    /// All that matches a condition that only depends on the object.
    fn matching(&self, condition: &Condition) -> Set {
        let today = self.graph.today;
        let graph = self.graph;
        match condition {
            Condition::Child(_) | Condition::Under(_) => unreachable!("these need the links"),
            Condition::Kind(kind) => graph.all(|object| object.kind() == *kind),
            Condition::Url(prefix) => graph.all(|object| match &object.content {
                Content::Bookmark { url } => prefix.matches(url),
                _ => false,
            }),
            Condition::Before(when) => {
                let date = when.date(today);
                graph.all(|object| object.created < date)
            }
            Condition::After(when) => {
                let date = when.date(today);
                graph.all(|object| object.created > date)
            }
            Condition::CreatedBy(user) => graph.all(|object| object.creator == *user),
            Condition::OwnedBy(person) => graph.all(|object| object.owner == *person),
            Condition::ReadableBy(person) => {
                let identities = graph.identities(person);
                graph.all(|object| object.is_readable(&identities))
            }
        }
    }
}

impl Graph {
    /// The objects for which this is true, one by one.
    fn all(&self, is_true: impl Fn(&Object) -> bool) -> Set {
        let matching = (self.objects.values()).filter(|entry| is_true(&entry.object));
        matching.map(|entry| entry.id as u64).collect()
    }

    fn identities(&self, person: &Person) -> Vec<Person> {
        let groups = match person {
            Person::User(name) => self.groups.get(name).cloned(),
            _ => None,
        };
        store::counts_as(person, groups.unwrap_or_default())
    }
}
