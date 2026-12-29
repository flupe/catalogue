//! What satisfies a formula, for someone.

use std::{cell::RefCell, collections::HashMap, convert::Infallible};

use url::Url;

use super::{Answer, Graph, Set, ids, results::Results};
use crate::{
    formula::{Condition, Expr, Formula},
    model::{Content, Id, Key, Kind, Object, Person},
    store::Entry,
};

/// A formula that is ready to run, as many times as needed.
pub type Prepared = Expr<Part>;

/// A condition of a [`Prepared`] formula.
pub enum Part {
    /// What satisfies the condition, when it doesn't depend on the queries.
    Found(Set),
    // These two depend on the results of a query.
    Child(Id),
    Under(Id),
}

/// The catalogue from the point of view of someone. This is the only place that
/// decides what they can read: the rest doesn't exist for them.
pub struct View<'a> {
    pub graph: &'a Graph,
    /// Everyone that they count as. See [`Graph::identities`].
    pub identities: Vec<Person>,
    /// All that they can read.
    visible: Set,
    /// What satisfies the conditions already met, unless they depend on the queries.
    known: RefCell<HashMap<Condition, Set>>,
}

impl<'a> View<'a> {
    pub fn new(graph: &'a Graph, person: &Person) -> Self {
        let identities = graph.identities(person);
        Self {
            graph,
            visible: graph.all(|object| object.is_readable(&identities)),
            identities,
            known: RefCell::default(),
        }
    }

    pub fn get(&self, id: Id) -> Option<&'a Entry> {
        let is_visible = self.visible.contains(id as u64);
        is_visible.then(|| &self.graph.objects[&id])
    }

    /// What they own in the trash, starting with the last deleted.
    pub fn trash(&self) -> impl Iterator<Item = &'a Entry> {
        let trash = self.graph.trash.iter();
        trash.filter(|entry| self.identities.contains(&entry.object.owner))
    }

    /// All that they can read, starting with the oldest.
    pub fn all(&self) -> impl Iterator<Item = &'a Entry> {
        self.visible
            .iter()
            .map(|id| &self.graph.objects[&(id as Id)])
    }

    /// The tag or query with this owner and name.
    pub fn named(&self, owner: &Person, key: &Key) -> Option<&'a Entry> {
        self.get(*self.graph.named.get(owner)?.get(key)?)
    }

    /// The bookmarks with this address.
    pub fn at_address(&self, url: &Url) -> impl Iterator<Item = &'a Entry> {
        let ids = self.graph.addresses.get(url).into_iter().flatten();
        ids.filter_map(|id| self.get(*id))
    }

    /// The tags that are on an object.
    pub fn tags_of(&self, id: Id) -> impl Iterator<Item = &'a Entry> {
        let tags = self.graph.tagged.iter();
        let tags = tags.filter(move |(_, tagged)| tagged.contains(id as u64));
        tags.filter_map(|(tag, _)| self.get(*tag))
    }

    /// What satisfies a formula. Returns `None` if it's malformed: it mentions something
    /// that doesn't exist, that this person can't read, or that is itself malformed.
    pub fn search(&self, formula: &Formula) -> Option<Answer> {
        let Graph {
            certain, possible, ..
        } = self.graph;
        if !self.is_well_formed(formula, certain) {
            return None;
        }
        let formula = self.prepare(formula);
        let found = self.satisfying(&formula, certain, possible);
        let maybe = self.satisfying(&formula, possible, certain);
        Some(Answer {
            undecided: ids(&(&maybe - &found)),
            results: ids(&found),
        })
    }

    /// What a tag or saved query directly contains.
    pub fn inside(&self, id: Id) -> impl Iterator<Item = &'a Entry> {
        let children = self.children(id, &self.graph.certain);
        children.into_iter().filter_map(|id| self.get(id as Id))
    }

    /// Is this object in the results of a saved query, for its owner?
    pub fn is_result(&self, id: Id, query: Id) -> bool {
        let results = self.graph.certain.get(&query);
        results.is_some_and(|results| results.contains(id as u64))
    }

    /// Does this formula only mention what this person can read, and no malformed query?
    /// `results` contains the other queries.
    pub fn is_well_formed(&self, formula: &Formula, results: &Results) -> bool {
        formula.mentions().iter().all(|id| {
            self.visible.contains(*id as u64)
                && (self.graph.objects[id].object.kind() != Kind::Query || results.contains_key(id))
        })
    }

    /// Finds what satisfies the conditions that don't depend on the queries.
    pub fn prepare(&self, formula: &Formula) -> Prepared {
        let Ok(prepared) = formula.try_map(&mut |condition| {
            let part = match (self.fixed(condition), condition) {
                (Some(found), _) => Part::Found(found),
                (None, Condition::Child(id)) => Part::Child(*id),
                (None, Condition::Under(id)) => Part::Under(*id),
                (None, _) => unreachable!("the others only depend on the objects"),
            };
            Ok::<_, Infallible>(part)
        });
        prepared
    }

    /// What satisfies a condition, or `None` if it depends on the results of a query.
    /// It's only computed once, even for several formulas.
    fn fixed(&self, condition: &Condition) -> Option<Set> {
        if let Some(found) = self.known.borrow().get(condition) {
            return Some(found.clone());
        }
        let objects = &self.graph.objects;
        let is_query = |id| (objects.get(&id)).is_some_and(|it| it.object.kind() == Kind::Query);
        let found = match condition {
            Condition::Child(id) | Condition::Under(id) if is_query(*id) => return None,
            Condition::Child(id) => self.children(*id, &Results::new()),
            Condition::Under(id) => {
                let found = self.under(*id, &Results::new());
                if ids(&(&found & &self.graph.opened))
                    .into_iter()
                    .any(is_query)
                {
                    return None;
                }
                found
            }
            condition => &self.visible & &self.matching(condition),
        };
        let mut known = self.known.borrow_mut();
        known.insert(condition.clone(), found.clone());
        Some(found)
    }

    /// The visible objects that satisfy a formula, given the results of the saved
    /// queries.
    ///
    /// `inside_not` are the results to use inside a `not`. When looking for what is
    /// certain, we can only exclude an object if it's not even possible, and the other
    /// way around.
    pub fn satisfying(&self, formula: &Prepared, results: &Results, inside_not: &Results) -> Set {
        let satisfying = |part| self.satisfying(part, results, inside_not);
        match formula {
            Expr::Not(a) => &self.visible - &self.satisfying(a, inside_not, results),
            Expr::And(a, b) => &satisfying(a) & &satisfying(b),
            Expr::Or(a, b) => &satisfying(a) | &satisfying(b),
            Expr::Is(Part::Child(id)) => self.children(*id, results),
            Expr::Is(Part::Under(id)) => self.under(*id, results),
            Expr::Is(Part::Found(found)) => found.clone(),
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

    /// Everyone that `person` counts as: themselves, their groups, and everyone. They
    /// can read an object if one of these is its owner or a reader.
    pub fn identities(&self, person: &Person) -> Vec<Person> {
        let groups = match person {
            Person::User(name) => self.groups.get(name).cloned(),
            _ => None,
        };
        let mut all = vec![person.clone()];
        all.extend(groups.unwrap_or_default());
        if *person != Person::Public {
            all.extend([Person::SignedUsers, Person::Public]);
        }
        all
    }
}
