//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first.
//!
//! The difficulty is that queries can depend on each other, or on themselves: a
//! query placed under a tag adds its results to this tag, which other queries
//! mention. So we start from approximate results, and improve them until nothing
//! changes. See `Engine::solve`.

use std::collections::HashMap;

use fixedbitset::FixedBitSet;

use crate::{
    formula::{Condition, Expr, Formula},
    model::{Catalogue, Content, Id, Object, Person},
};

/// A set of objects, as positions in `Catalogue::objects`.
type Set = FixedBitSet;

/// The results of all the queries of a catalogue, ready to answer searches.
///
/// Objects are designated by their position in `Catalogue::objects` rather than by
/// id, so that a set of objects is an array of bits, where unions and intersections
/// are very fast.
pub struct Engine<'a> {
    catalogue: &'a Catalogue,
    /// Position of each object.
    positions: HashMap<Id, usize>,
    /// What each tag or query directly contains: what is tagged with it, or its
    /// results. `certain[i]` is about the object at position `i`, and is empty for
    /// a bookmark.
    certain: Vec<Set>,
    /// The same, with the undecided results in addition.
    possible: Vec<Set>,
    /// The malformed queries. They contain nothing.
    malformed: Set,
}

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

/// The formula mentions something that doesn't exist, that the person can't read,
/// or that is itself malformed.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("this mentions something that doesn't exist, or a broken query")]
pub struct Malformed;

/// A [`Condition`] prepared for a given person, to be evaluated many times.
enum Step {
    /// These two hold the position of the tag or query.
    Under(usize),
    Child(usize),
    /// Other conditions only depend on the object itself, so they are replaced by
    /// what satisfies them.
    Fixed(Set),
}

/// A query that isn't malformed, ready to be run.
struct Program {
    /// Position of the query.
    query: usize,
    /// What its owner can read.
    view: Set,
    formula: Expr<Step>,
}

impl<'a> Engine<'a> {
    /// Runs all the queries.
    pub fn new(catalogue: &'a Catalogue) -> Self {
        let objects = &catalogue.objects;
        let positions: HashMap<_, _> = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
        // The only time we go through the taggings. Then `tagged[i]` directly gives
        // what is tagged with the object at position `i`.
        let mut tagged = vec![Set::with_capacity(objects.len()); objects.len()];
        for tagging in &catalogue.taggings {
            tagged[positions[&tagging.tag]].insert(positions[&tagging.target]);
        }
        let mut engine = Self {
            catalogue,
            positions,
            certain: tagged.clone(),
            possible: tagged,
            malformed: Set::with_capacity(objects.len()),
        };
        let programs = engine.prepare_queries();
        engine.solve(&programs);
        engine
    }

    /// What satisfies a formula, among what `person` can read.
    pub fn search(&self, person: &Person, formula: &Formula) -> Result<Answer, Malformed> {
        let view = self.view(person);
        let formula = self.prepare(formula, &view)?;
        let results = eval(&formula, &view, &self.certain, &self.possible);
        let mut undecided = eval(&formula, &view, &self.possible, &self.certain);
        undecided.difference_with(&results);
        Ok(Answer {
            results: self.ids(&results),
            undecided: self.ids(&undecided),
        })
    }

    pub fn is_malformed(&self, query: Id) -> bool {
        self.positions
            .get(&query)
            .is_some_and(|&i| self.malformed.contains(i))
    }

    fn ids(&self, set: &Set) -> Vec<Id> {
        set.ones().map(|i| self.catalogue.objects[i].id).collect()
    }

    fn select(&self, f: impl Fn(&Object) -> bool) -> Set {
        let mut set = Set::with_capacity(self.catalogue.objects.len());
        set.extend(
            (self.catalogue.objects.iter().enumerate())
                .filter(|(_, object)| f(object))
                .map(|(i, _)| i),
        );
        set
    }

    /// What this person can read.
    fn view(&self, person: &Person) -> Set {
        self.select(|object| self.catalogue.can_read(person, object))
    }

    fn prepare(&self, formula: &Formula, view: &Set) -> Result<Expr<Step>, Malformed> {
        let find = |id: &Id| {
            (self.positions.get(id).copied())
                .filter(|&i| view.contains(i) && !self.malformed.contains(i))
                .ok_or(Malformed)
        };
        formula.try_map(&mut |condition| {
            Ok(match condition {
                Condition::Under(id) => Step::Under(find(id)?),
                Condition::Child(id) => Step::Child(find(id)?),
                other => Step::Fixed(self.select(|o| satisfies(self.catalogue, o, other))),
            })
        })
    }

    /// Prepares the queries that are not malformed.
    fn prepare_queries(&mut self) -> Vec<Program> {
        // A query can become malformed because another one is, so start again until
        // there is no new one.
        loop {
            let mut programs = Vec::new();
            let mut malformed = Set::with_capacity(self.catalogue.objects.len());
            for (query, object) in self.catalogue.objects.iter().enumerate() {
                if let Content::Query { formula, .. } = &object.content {
                    let view = self.view(&object.owner);
                    match self.prepare(formula, &view) {
                        Ok(formula) => programs.push(Program {
                            query,
                            view,
                            formula,
                        }),
                        Err(Malformed) => malformed.insert(query),
                    }
                }
            }
            if malformed == self.malformed {
                return programs;
            }
            self.malformed = malformed;
        }
    }

    /// Finds the `certain` and `possible` results of all the queries.
    ///
    /// Too few results inside a `not` give too many results, and the other way
    /// around. So, starting from nothing being certain:
    /// - what is certain, used inside each `not`, gives all that is possible;
    /// - what is possible, used inside each `not`, gives what is certain.
    ///
    /// Each round, more is certain and less is possible, until nothing changes. The
    /// difference is then undecided, like the results of `foo := not under:foo`.
    ///
    /// This is the alternating fixpoint, for the well-founded semantics.
    fn solve(&mut self, programs: &[Program]) {
        // Without any result: only what is tagged.
        let nothing = self.certain.clone();
        loop {
            self.possible = least(programs, nothing.clone(), &self.certain);
            let certain = least(programs, nothing.clone(), &self.possible);
            if certain == self.certain {
                return;
            }
            self.certain = certain;
        }
    }
}

/// The smallest contents that agree with the formulas, when `excluded` is used
/// inside each `not`. Since it's fixed, contents can only grow, so this ends.
fn least(programs: &[Program], mut contents: Vec<Set>, excluded: &[Set]) -> Vec<Set> {
    loop {
        let mut changed = false;
        for program in programs {
            let results = eval(&program.formula, &program.view, &contents, excluded);
            changed |= results != contents[program.query];
            contents[program.query] = results;
        }
        if !changed {
            return contents;
        }
    }
}

/// What satisfies the formula inside `view`. `excluded` replaces `contents` inside
/// a `not`, and they are swapped again at each nested one.
fn eval(formula: &Expr<Step>, view: &Set, contents: &[Set], excluded: &[Set]) -> Set {
    match formula {
        Expr::Is(Step::Fixed(set)) => set & view,
        Expr::Is(Step::Child(i)) => &contents[*i] & view,
        Expr::Is(Step::Under(i)) => under(*i, view, contents),
        Expr::Not(a) => {
            let mut set = view.clone();
            set.difference_with(&eval(a, view, excluded, contents));
            set
        }
        Expr::And(a, b) => {
            let mut set = eval(a, view, contents, excluded);
            set.intersect_with(&eval(b, view, contents, excluded));
            set
        }
        Expr::Or(a, b) => {
            let mut set = eval(a, view, contents, excluded);
            set.union_with(&eval(b, view, contents, excluded));
            set
        }
    }
}

/// Opens `start`, then the tags and queries inside, and so on. What was already
/// found is not opened again, so cycles are not a problem.
fn under(start: usize, view: &Set, contents: &[Set]) -> Set {
    let mut found = &contents[start] & view;
    let mut to_open: Vec<usize> = found.ones().collect();
    while let Some(i) = to_open.pop() {
        let mut new = &contents[i] & view;
        new.difference_with(&found);
        to_open.extend(new.ones());
        found.union_with(&new);
    }
    found
}

fn satisfies(catalogue: &Catalogue, object: &Object, condition: &Condition) -> bool {
    match condition {
        Condition::Under(_) | Condition::Child(_) => unreachable!("depends on other objects"),
        Condition::Kind(kind) => object.kind() == *kind,
        Condition::Url(prefix) => {
            matches!(&object.content, Content::Bookmark { url } if prefix.matches(url))
        }
        Condition::Before(when) => object.created < when.date(catalogue.today),
        Condition::After(when) => object.created > when.date(catalogue.today),
        Condition::CreatedBy(user) => object.creator == *user,
        Condition::OwnedBy(person) => object.owner == *person,
        Condition::ReadableBy(person) => catalogue.can_read(person, object),
    }
}

#[cfg(test)]
mod tests {
    //! The examples of docs/semantics.md, then the permissions.

    use jiff::civil::date;

    use super::*;
    use crate::model::{Name, Tagging};

    /// Objects are identified by their title. Tags and queries also have it as key.
    struct World(Catalogue);

    impl World {
        /// Three public bookmarks. Only Alien is tagged with `movies`.
        fn new() -> Self {
            let mut world = Self(Catalogue {
                objects: vec![],
                taggings: vec![],
                groups: HashMap::from([("peio".into(), ["cinema".into()].into())]),
                today: date(2026, 12, 31),
            });
            for title in ["alien", "brazil", "casablanca"] {
                world.bookmark("g:public", title);
            }
            world.tag("g:public", "movies", &["alien"]);
            world
        }

        fn add(&mut self, owner: &str, title: &str, content: Content) -> &mut Object {
            self.0.objects.push(Object {
                id: self.0.objects.len() as Id + 1,
                title: title.into(),
                owner: owner.parse().unwrap(),
                readers: vec![],
                creator: "lucas".into(),
                created: date(2026, 1, 1),
                content,
            });
            self.0.objects.last_mut().unwrap()
        }

        fn bookmark(&mut self, owner: &str, title: &str) -> &mut Object {
            let url = format!("https://{title}.org").parse().unwrap();
            self.add(owner, title, Content::Bookmark { url })
        }

        fn tag(&mut self, owner: &str, title: &str, targets: &[&str]) {
            let key = title.parse().unwrap();
            self.add(owner, title, Content::Tag { key });
            for target in targets {
                self.put(target, title);
            }
        }

        fn put(&mut self, target: &str, tag: &str) {
            let [tag, target] = [tag, target].map(|title| self.id(title));
            self.0.taggings.push(Tagging { tag, target });
        }

        /// The formula can mention anything: the query itself, or even what its
        /// owner can't read.
        fn query(&mut self, owner: &str, title: &str, formula: &str) {
            let key = title.parse().unwrap();
            let nothing = Formula::Is(Condition::Under(0));
            let content = Content::Query {
                key,
                formula: nothing,
            };
            self.add(owner, title, content);
            self.set(title, formula);
        }

        fn set(&mut self, title: &str, text: &str) {
            let new = self.formula(text);
            let i = self.0.objects.iter().position(|o| o.title == title);
            match &mut self.0.objects[i.unwrap()].content {
                Content::Query { formula, .. } => *formula = new,
                _ => panic!("{title} is not a query"),
            }
        }

        fn id(&self, title: &str) -> Id {
            let found = self.0.objects.iter().find(|o| o.title == title);
            found.unwrap_or_else(|| panic!("no {title}")).id
        }

        fn formula(&self, text: &str) -> Formula {
            let find = |name: &Name| Some(self.id(&name.key.to_string()));
            Formula::parse(text, &Person::Public, find).unwrap()
        }

        /// The titles of the results, and of the undecided objects.
        fn search(&self, person: &str, formula: &str) -> (String, String) {
            let engine = Engine::new(&self.0);
            let answer = engine
                .search(&person.parse().unwrap(), &self.formula(formula))
                .unwrap();
            let titles = |ids: Vec<Id>| {
                let title = |id| self.0.objects.iter().find(|o| o.id == id).unwrap();
                let titles: Vec<_> = ids.into_iter().map(|id| title(id).title.clone()).collect();
                titles.join(" ")
            };
            (titles(answer.results), titles(answer.undecided))
        }

        #[track_caller]
        fn check(&self, person: &str, formula: &str, results: &str, undecided: &str) {
            let expected = (results.to_owned(), undecided.to_owned());
            assert_eq!(self.search(person, formula), expected, "{formula}");
        }

        fn is_malformed(&self, title: &str) -> bool {
            Engine::new(&self.0).is_malformed(self.id(title))
        }
    }

    #[test]
    fn hierarchy() {
        let mut w = World::new();
        w.tag("g:public", "horror", &["brazil"]);
        w.put("horror", "movies");
        w.check("g:public", "child:movies", "alien horror", "");
        w.check("g:public", "under:movies", "alien brazil horror", "");
        w.check(
            "g:public",
            "under:movies not under:horror",
            "alien horror",
            "",
        );
        // A cycle: each one is under itself.
        w.put("movies", "horror");
        w.check("g:public", "under:horror", "alien brazil movies horror", "");
    }

    #[test]
    fn query_under_a_tag() {
        let mut w = World::new();
        w.query("g:public", "q", "url:brazil.org");
        w.put("q", "movies");
        w.check("g:public", "child:movies", "alien q", "");
        w.check("g:public", "under:movies", "alien brazil q", "");
    }

    #[test]
    fn query_that_excludes_itself() {
        let mut w = World::new();
        w.query("g:public", "foo", "not under:foo");
        let all = "alien brazil casablanca movies foo";
        w.check("g:public", "under:foo", "", all);
        w.check("g:public", "not under:foo", "", all);
    }

    #[test]
    fn query_that_only_includes_itself() {
        let mut w = World::new();
        w.query("g:public", "foo", "under:foo");
        w.check("g:public", "under:foo", "", "");
    }

    #[test]
    fn query_that_excludes_its_tag() {
        let mut w = World::new();
        w.query("g:public", "other", "kind:bookmark not under:movies");
        w.put("other", "movies");
        w.check("g:public", "child:other", "", "brazil casablanca");
        w.check(
            "g:public",
            "under:movies",
            "alien other",
            "brazil casablanca",
        );
        // Only depends on what is tagged, so there is no contradiction.
        w.set("other", "kind:bookmark not child:movies");
        w.check("g:public", "child:other", "brazil casablanca", "");
    }

    #[test]
    fn queries_that_exclude_each_other() {
        let mut w = World::new();
        w.tag("g:public", "a", &[]);
        w.tag("g:public", "b", &[]);
        w.query("g:public", "p", "url:brazil.org not under:b");
        w.query("g:public", "q", "url:brazil.org not under:a");
        w.put("p", "a");
        w.put("q", "b");
        w.check("g:public", "child:p", "", "brazil");
        w.check("g:public", "child:q", "", "brazil");
    }

    #[test]
    fn queries_run_as_their_owner() {
        let mut w = World::new();
        w.bookmark("u:lucas", "diary");
        w.bookmark("g:cinema", "tickets");
        w.query("u:lucas", "all", "kind:bookmark");
        let all = w.0.objects.last_mut().unwrap();
        all.readers.push(Person::Public);
        // Lucas isn't in the group, and Peio can't read the diary.
        w.check("u:lucas", "child:all", "alien brazil casablanca diary", "");
        w.check("u:peio", "child:all", "alien brazil casablanca", "");
        w.check("u:peio", "owned-by:g:cinema", "tickets", "");
        w.check(
            "g:public",
            "readable-by:u:peio not readable-by:g:public",
            "",
            "",
        );
    }

    #[test]
    fn malformed_queries() {
        let mut w = World::new();
        w.tag("u:lucas", "secret", &["brazil"]);
        w.query("u:lucas", "mine", "under:secret");
        w.query("g:public", "ours", "not under:secret");
        w.query("g:public", "other", "not under:ours");
        w.put("other", "movies");
        assert!(!w.is_malformed("mine"));
        assert!(w.is_malformed("ours"));
        assert!(w.is_malformed("other"));
        w.check("g:public", "under:movies", "alien other", "");
        let search = |person: Person| Engine::new(&w.0).search(&person, &w.formula("under:ours"));
        assert_eq!(search(Person::Public), Err(Malformed));
    }

    #[test]
    fn dates_exclude_the_day_itself() {
        let w = World::new();
        w.check("g:public", "after:2026-01-01", "", "");
        w.check("g:public", "kind:tag before:2026-01-02", "movies", "");
        w.check("g:public", "after:1y kind:tag", "movies", "");
        w.check("g:public", "after:6m", "", "");
    }
}
