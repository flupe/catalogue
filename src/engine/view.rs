//! What satisfies a formula, for someone.

use super::{Graph, Node, Set, ids, results::Results};
use crate::{
    formula::{Condition, Expr, Formula},
    model::{Id, Kind, Person},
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
        let nodes = graph.nodes.iter();
        let visible = nodes.filter(|(_, node)| node.is_readable(&identities));
        Self {
            graph,
            visible: visible.map(|(id, _)| *id as u64).collect(),
        }
    }

    /// Does this formula only mention what this person can read, and no malformed query?
    /// `results` contains the other queries.
    pub fn is_well_formed(&self, formula: &Formula, results: &Results) -> bool {
        formula.mentions().iter().all(|id| {
            self.visible.contains(*id as u64)
                && (self.graph.nodes[id].kind != Kind::Query || results.contains_key(id))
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
        let is_true: Box<dyn Fn(&Node) -> bool> = match condition {
            Condition::Child(_) | Condition::Under(_) => unreachable!("these need the links"),
            Condition::Kind(kind) => Box::new(|node| node.kind == *kind),
            Condition::Url(prefix) => {
                Box::new(|node| node.url.as_ref().is_some_and(|url| prefix.matches(url)))
            }
            Condition::Before(when) => {
                let date = when.date(today);
                Box::new(move |node| node.created < date)
            }
            Condition::After(when) => {
                let date = when.date(today);
                Box::new(move |node| node.created > date)
            }
            Condition::CreatedBy(user) => Box::new(|node| node.creator == *user),
            Condition::OwnedBy(person) => Box::new(|node| node.owner == *person),
            Condition::ReadableBy(person) => {
                let identities = self.graph.identities(person);
                Box::new(move |node| node.is_readable(&identities))
            }
        };
        let matching = self.graph.nodes.iter().filter(|(_, node)| is_true(node));
        matching.map(|(id, _)| *id as u64).collect()
    }
}

impl Graph {
    fn identities(&self, person: &Person) -> Vec<Person> {
        let groups = match person {
            Person::User(name) => self.groups.get(name).cloned(),
            _ => None,
        };
        store::counts_as(person, groups.unwrap_or_default())
    }
}

impl Node {
    /// The same rule as [`store::readable`].
    fn is_readable(&self, identities: &[Person]) -> bool {
        let mut allowed = self.readers.iter().chain([&self.owner]);
        allowed.any(|person| identities.contains(person))
    }
}
