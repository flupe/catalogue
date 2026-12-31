//! What satisfies a formula, for someone.

use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::HashMap,
    ops::Bound::{Excluded, Unbounded},
};

use url::Url;

use super::{Answer, Graph, Set, ids, results::Results};
use crate::{
    formula::{Condition, Expr, Formula, Property},
    model::{Content, Id, Key, Kind, Person},
    store::Entry,
};

/// A formula that is ready to run, as many times as needed.
pub type Prepared = Expr<Part>;

/// A condition of a [`Prepared`] formula.
#[derive(Clone)]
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
    /// The conditions that are already prepared.
    known: RefCell<HashMap<Condition, Part>>,
}

impl<'a> View<'a> {
    pub fn new(graph: &'a Graph, person: &Person) -> Self {
        let identities = graph.identities(person);
        Self {
            graph,
            visible: graph.readable(&identities),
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
        let trash = self.graph.trash.values();
        let mut mine: Vec<_> = trash
            .filter(|saved| self.identities.contains(&saved.entry.object.owner))
            .collect();
        mine.sort_by_key(|saved| Reverse((&saved.trashed, saved.entry.id)));
        mine.into_iter().map(|saved| &saved.entry)
    }

    /// All that they can read, starting with the oldest.
    pub fn all(&self) -> impl Iterator<Item = &'a Entry> {
        self.visible
            .iter()
            .map(|id| &self.graph.objects[&(id as Id)])
    }

    /// All the tags and queries that they can read, without looking at the bookmarks.
    pub fn all_named(&self) -> impl Iterator<Item = &'a Entry> {
        let ids = self.graph.named.values().flat_map(HashMap::values);
        ids.filter_map(|id| self.get(*id))
    }

    /// The bookmarks, starting with the latest.
    pub fn latest_bookmarks(&self) -> impl Iterator<Item = &'a Entry> {
        let entries = self.graph.dates.iter().rev();
        let entries = entries.filter_map(|(_, id)| self.get(*id));
        entries.filter(|entry| entry.object.kind() == Kind::Bookmark)
    }

    /// The people that appear on objects: owners, readers and creators.
    pub fn people(&self) -> impl Iterator<Item = Person> {
        let all = self.graph.having.iter();
        let visible = all.filter(|(_, objects)| !objects.is_disjoint(&self.visible));
        visible.filter_map(|(property, _)| match property {
            Property::CreatedBy(name) => Some(Person::User(name.clone())),
            Property::ReadableBy(person) => Some(person.clone()),
            _ => None,
        })
    }

    /// The tag or query with this owner and name.
    pub fn named(&self, owner: &Person, key: &Key) -> Option<&'a Entry> {
        self.get(*self.graph.named.get(owner)?.get(key)?)
    }

    /// The bookmarks with this address.
    pub fn at_address(&self, url: &Url) -> impl Iterator<Item = &'a Entry> {
        let all = (url.clone(), Id::MIN)..=(url.clone(), Id::MAX);
        let entries = self.graph.addresses.range(all);
        entries.filter_map(|(_, id)| self.get(*id))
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

    /// The same, without the bookmarks.
    pub fn folders_in(&self, id: Id) -> impl Iterator<Item = &'a Entry> {
        let bookmarks = self.graph.having(&Property::Kind(Kind::Bookmark));
        let folders = self.children(id, &self.graph.certain) - bookmarks;
        folders.into_iter().filter_map(|id| self.get(id as Id))
    }

    /// Can someone go from each of these objects to the next one, by following links?
    /// See `web/place.rs`.
    ///
    /// The page of a tag also lists what is undecided, hence `possible`.
    pub fn is_path(&self, steps: &[Id]) -> bool {
        let possible = &self.graph.possible;
        steps.windows(2).all(|pair| {
            let (container, id) = (pair[0], pair[1]);
            let is_bookmark =
                (self.get(id)).is_some_and(|entry| entry.object.kind() == Kind::Bookmark);
            let listed = if is_bookmark {
                self.under(container, possible)
            } else {
                self.children(container, possible)
            };
            listed.contains(id as u64)
        })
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

    /// Finds what satisfies the conditions that don't depend on the queries. This is only
    /// done once for each condition, even for several formulas.
    pub fn prepare(&self, formula: &Formula) -> Prepared {
        match formula {
            Expr::Is(condition) => {
                let known = self.known.borrow().get(condition).cloned();
                Expr::Is(known.unwrap_or_else(|| {
                    let part = self.part(condition);
                    let mut known = self.known.borrow_mut();
                    known.insert(condition.clone(), part.clone());
                    part
                }))
            }
            Expr::Not(a) => self.prepare(a).negate(),
            Expr::And(a, b) => self.prepare(a).and(self.prepare(b)),
            Expr::Or(a, b) => self.prepare(a).or(self.prepare(b)),
            Expr::Under(a) => {
                let a = self.prepare(a);
                let mut is_found = true;
                a.for_each(&mut |part| is_found &= matches!(part, Part::Found(_)));
                if is_found {
                    let none = Results::new();
                    let found = self.with_inside(self.satisfying(&a, &none, &none), &none);
                    if !self.opens_query(&found) {
                        return Expr::Is(Part::Found(found));
                    }
                }
                a.under()
            }
        }
    }

    fn part(&self, condition: &Condition) -> Part {
        let objects = &self.graph.objects;
        let is_query = |id| (objects.get(&id)).is_some_and(|it| it.object.kind() == Kind::Query);
        match condition {
            Condition::Child(id) if is_query(*id) => Part::Child(*id),
            Condition::Under(id) if is_query(*id) => Part::Under(*id),
            Condition::Child(id) => Part::Found(self.children(*id, &Results::new())),
            Condition::Under(id) => {
                let found = self.under(*id, &Results::new());
                if self.opens_query(&found) {
                    Part::Under(*id)
                } else {
                    Part::Found(found)
                }
            }
            Condition::Has(property) => Part::Found(&self.visible & &self.graph.having(property)),
        }
    }

    /// Is there an open query in these objects? What is inside then depends on its results.
    fn opens_query(&self, objects: &Set) -> bool {
        let opened = ids(&(objects & &self.graph.opened));
        let kind = |id| self.graph.objects[&id].object.kind();
        opened.into_iter().any(|id| kind(id) == Kind::Query)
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
            Expr::Under(a) => self.with_inside(satisfying(a), results),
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
    fn under(&self, id: Id, results: &Results) -> Set {
        self.with_inside(self.children(id, results), results)
    }

    /// These objects, and what they contain, at any depth.
    fn with_inside(&self, mut found: Set, results: &Results) -> Set {
        let mut to_open = ids(&(&found & &self.graph.opened));
        while let Some(id) = to_open.pop() {
            // Tags can contain each other, so only open what is new.
            let new = &self.children(id, results) - &found;
            to_open.extend(ids(&(&new & &self.graph.opened)));
            found |= new;
        }
        found
    }
}

impl Graph {
    /// All the objects that have a property.
    pub(super) fn having(&self, property: &Property) -> Set {
        match property {
            Property::Kind(_) | Property::CreatedBy(_) | Property::OwnedBy(_) => {
                self.having.get(property).cloned().unwrap_or_default()
            }
            Property::ReadableBy(person) => self.readable(&self.identities(person)),
            Property::Url(prefix) => {
                let hosts = self.hosts.iter();
                let hosts = hosts.filter(|(host, _)| prefix.matches_host(host));
                let ids = hosts.flat_map(|(_, bookmarks)| bookmarks);
                ids.filter(|id| match &self.objects[&(*id as Id)].object.content {
                    Content::Bookmark { url } => prefix.matches(url),
                    _ => false,
                })
                .collect()
            }
            Property::Before(when) => {
                let start = (when.date(self.today), Id::MIN);
                self.dates
                    .range(..start)
                    .map(|(_, id)| *id as u64)
                    .collect()
            }
            Property::Is(tag_or_query) => {
                let mut set = Set::new();
                set.insert(*tag_or_query as u64);
                set
            },
            Property::After(when) => {
                let end = (when.date(self.today), Id::MAX);
                let after = self.dates.range((Excluded(end), Unbounded));
                after.map(|(_, id)| *id as u64).collect()
            }
        }
    }

    /// What can be read by someone who counts as all of these `identities`.
    fn readable(&self, identities: &[Person]) -> Set {
        let sets = identities.iter();
        sets.filter_map(|person| self.having.get(&Property::ReadableBy(person.clone())))
            .fold(Set::new(), |all, objects| all | objects)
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
