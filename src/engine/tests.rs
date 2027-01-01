//! The examples of docs/semantics.md, then the permissions.

use std::{cell::RefCell, slice};

use jiff::civil::date;
use r2d2::PooledConnection;
use r2d2_sqlite::SqliteConnectionManager;

use super::*;
use crate::{
    formula::{Condition, Formula},
    model::{Content, Object},
    store::{self, Transaction},
};

/// Objects are identified by their title. Tags and queries also have it as key.
struct World(PooledConnection<SqliteConnectionManager>);

impl World {
    /// Three public bookmarks. Only Alien is tagged with `movies`.
    fn new() -> Self {
        let world = Self(store::open_in_memory().unwrap().get().unwrap());
        for title in ["alien", "brazil", "casablanca"] {
            world.bookmark("public", title);
        }
        world.tag("public", "movies", &["alien"]);
        world
    }

    fn change<T>(&self, f: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> T {
        let transaction = self.0.unchecked_transaction().unwrap().into();
        let result = f(&transaction).unwrap();
        transaction.commit().unwrap();
        result
    }

    fn add(&self, owner: &str, title: &str, content: Content) {
        let object = Object {
            title: title.into(),
            owner: owner.parse().unwrap(),
            readers: vec![],
            creator: "lucas".into(),
            created: date(2026, 1, 1),
            content,
        };
        self.change(|db| store::add(db, &object, ""));
    }

    fn bookmark(&self, owner: &str, title: &str) {
        let url = format!("https://{title}.org").parse().unwrap();
        self.add(owner, title, Content::Bookmark { url });
    }

    fn tag(&self, owner: &str, title: &str, targets: &[&str]) {
        let key = title.parse().unwrap();
        self.add(owner, title, Content::Tag { key });
        for target in targets {
            self.put(target, title);
        }
    }

    fn put(&self, target: &str, tag: &str) {
        let [tag, target] = [tag, target].map(|title| self.id(title));
        self.change(|db| store::add_tagging(db, tag, target, "lucas", date(2026, 1, 1)));
    }

    /// Adds a closed query. The formula can mention anything: the query itself,
    /// or even what its owner can't read.
    fn query(&self, owner: &str, title: &str, formula: &str) {
        let content = Content::Query {
            key: title.parse().unwrap(),
            formula: Formula::Is(Condition::Under(0)),
            open: false,
        };
        self.add(owner, title, content);
        self.set(title, formula);
    }

    fn open_query(&self, owner: &str, title: &str, formula: &str) {
        self.query(owner, title, formula);
        self.run("UPDATE object SET open = 1 WHERE title = ?", title);
    }

    fn set(&self, title: &str, formula: &str) {
        let formula = self.formula(formula).to_stored();
        self.run(
            &format!("UPDATE object SET formula = '{formula}' WHERE title = ?"),
            title,
        );
    }

    fn run(&self, sql: &str, title: &str) {
        assert_eq!(self.0.execute(sql, [title]).unwrap(), 1, "no {title}");
    }

    fn id(&self, title: &str) -> Id {
        let sql = "SELECT id FROM object WHERE title = ?";
        self.0.query_row(sql, [title], |row| row.get(0)).unwrap()
    }

    fn formula(&self, text: &str) -> Formula {
        Formula::parse(text, &Person::Public, |name| {
            Some(self.id(&name.key.to_string()))
        })
        .unwrap()
    }

    fn search(&self, person: &str, formula: &str) -> Option<Answer> {
        let (person, formula) = (person.parse().unwrap(), self.formula(formula));
        let graph = self.change(|db| Graph::load(db, date(2026, 12, 31)));
        View::new(&graph, &person).search(&formula)
    }

    /// Compares the titles of the results, and of the undecided objects.
    #[track_caller]
    fn check(&self, person: &str, formula: &str, results: &str, undecided: &str) {
        let titles = |ids: Vec<Id>| {
            let sql = "SELECT title FROM object WHERE id = ?";
            let title = |id| self.0.query_row(sql, [id], |row| row.get(0));
            let titles: rusqlite::Result<Vec<String>> = ids.into_iter().map(title).collect();
            titles.unwrap().join(" ")
        };
        let answer = self.search(person, formula).unwrap();
        let found = (titles(answer.results), titles(answer.undecided));
        assert_eq!(found, (results.into(), undecided.into()), "{formula}");
    }

    fn is_malformed(&self, person: &str, formula: &str) -> bool {
        self.search(person, formula).is_none()
    }
}

#[test]
fn hierarchy() {
    let w = World::new();
    w.tag("public", "horror", &["brazil"]);
    w.put("horror", "movies");
    w.check("public", "child:movies", "alien horror", "");
    w.check("public", "under:movies", "alien brazil horror", "");
    w.check(
        "public",
        "under:movies not under:horror",
        "alien horror",
        "",
    );
    // A cycle: each one is under itself.
    w.put("movies", "horror");
    w.check("public", "under:horror", "alien brazil movies horror", "");
}

/// Tags must be directly inside the step before, but bookmarks can be at any depth.
#[test]
fn paths() {
    let w = World::new();
    w.tag("public", "horror", &["brazil"]);
    w.tag("public", "culture", &["movies"]);
    w.put("horror", "movies");
    let is_path = |titles: &[&str]| {
        let steps: Vec<Id> = titles.iter().map(|title| w.id(title)).collect();
        let graph = w.change(|db| Graph::load(db, date(2026, 12, 31)));
        View::new(&graph, &Person::Public).is_path(&steps)
    };
    assert!(is_path(&["brazil"]));
    assert!(is_path(&["culture", "movies", "horror", "brazil"]));
    assert!(is_path(&["culture", "brazil"]));
    assert!(!is_path(&["culture", "horror", "brazil"]));
    assert!(!is_path(&["movies", "casablanca"]));
    assert!(!is_path(&["brazil", "movies"]));
}

#[test]
fn open_and_closed_queries() {
    let w = World::new();
    w.query("public", "closed", "url:brazil.org");
    w.open_query("public", "open", "url:casablanca.org");
    w.put("closed", "movies");
    w.put("open", "movies");
    w.check("public", "child:movies", "alien closed open", "");
    w.check("public", "under:movies", "alien casablanca closed open", "");
    for condition in ["child", "under"] {
        w.check("public", &format!("{condition}:closed"), "brazil", "");
        w.check("public", &format!("{condition}:open"), "casablanca", "");
    }
}

/// It's the same as with a query that has this formula.
#[test]
fn under_a_formula() {
    let w = World::new();
    w.tag("public", "horror", &["brazil"]);
    w.put("horror", "movies");
    w.check(
        "public",
        "under:(kind:tag)",
        "alien brazil movies horror",
        "",
    );
    w.check("public", "under:(url:alien.org)", "alien", "");
    w.check(
        "public",
        "kind:bookmark not under:(kind:tag)",
        "casablanca",
        "",
    );

    // Through an open query, but not through a closed one.
    w.query("public", "closed", "url:casablanca.org");
    w.put("closed", "horror");
    w.check(
        "public",
        "kind:bookmark under:(kind:tag)",
        "alien brazil",
        "",
    );
    w.open_query("public", "open", "url:casablanca.org");
    w.put("open", "horror");
    w.check("public", "kind:bookmark not under:(kind:tag)", "", "");

    // It contradicts itself, like `not under:movies` would.
    w.set("open", "kind:bookmark not under:(kind:tag)");
    w.check("public", "child:open", "", "casablanca");
    for formula in ["kind:tag", "child:open", "kind:query or url:alien.org"] {
        w.query("public", "same", formula);
        let search = |formula: &str| {
            let answer = w.search("public", formula).unwrap();
            (answer.results, answer.undecided)
        };
        assert_eq!(search(&format!("under:({formula})")), search("under:same"));
        w.run("DELETE FROM object WHERE title = ?", "same");
    }
}

#[test]
fn is_one_object() {
    let w = World::new();
    w.tag("public", "horror", &["alien"]);
    w.put("horror", "movies");
    w.check("public", "is:movies", "movies", "");
    w.check("public", "under:movies not is:horror", "alien", "");
    w.check("public", "under:(is:horror)", "alien horror", "");
    // It's a mention, so it must be visible, even inside a `not`.
    w.tag("~lucas", "secret", &[]);
    w.query("public", "others", "kind:tag not is:secret");
    w.check("~lucas", "is:secret", "secret", "");
    assert!(w.is_malformed("public", "not is:secret"));
    assert!(w.is_malformed("~lucas", "child:others"));
}

#[test]
fn loop_without_exclusion() {
    let w = World::new();
    w.query("public", "foo", "under:foo");
    w.check("public", "under:foo", "", "");
    w.query("public", "a", "url:alien.org");
    w.query("public", "b", "url:brazil.org or child:a");
    w.set("a", "url:alien.org or child:b");
    w.check("public", "child:a", "alien brazil", "");
    w.check("public", "child:b", "alien brazil", "");
}

#[test]
fn query_that_excludes_itself() {
    let w = World::new();
    w.query("public", "foo", "kind:tag");
    w.set("foo", "not under:foo");
    let all = "alien brazil casablanca movies foo";
    w.check("public", "under:foo", "", all);
    w.check("public", "not under:foo", "", all);
}

#[test]
fn query_that_excludes_its_tag() {
    let w = World::new();
    let formula = "kind:bookmark not under:movies";
    w.query("public", "other", formula);
    w.put("other", "movies");
    w.check("public", "child:other", "brazil casablanca", "");
    w.check("public", "under:movies", "alien other", "");

    let w = World::new();
    w.open_query("public", "other", formula);
    w.put("other", "movies");
    let undecided = "brazil casablanca";
    w.check("public", "child:other", "", undecided);
    w.check("public", "under:movies", "alien other", undecided);
    // Only depends on what is tagged, so there is no contradiction.
    w.set("other", "kind:bookmark not child:movies");
    w.check("public", "child:other", "brazil casablanca", "");
}

#[test]
fn queries_that_exclude_each_other() {
    let w = World::new();
    w.query("public", "p", "kind:tag");
    w.query("public", "q", "url:brazil.org not child:p");
    w.set("p", "url:brazil.org not child:q");
    w.check("public", "child:p", "", "brazil");
    w.check("public", "child:q", "", "brazil");
}

#[test]
fn queries_run_as_their_owner() {
    let w = World::new();
    w.0.execute("INSERT INTO membership VALUES ('peio', '@cinema')", [])
        .unwrap();
    w.bookmark("~lucas", "diary");
    w.bookmark("@cinema", "tickets");
    w.query("~lucas", "all", "kind:bookmark");
    w.run(
        "INSERT INTO reader SELECT id, 'public' FROM object WHERE title = ?",
        "all",
    );
    // Lucas isn't in the group, and Peio can't read the diary.
    w.check("~lucas", "child:all", "alien brazil casablanca diary", "");
    w.check("~peio", "child:all", "alien brazil casablanca", "");
    w.check("~peio", "owned-by:@cinema", "tickets", "");
    let private = "readable-by:~peio not readable-by:public";
    w.check("~peio", private, "tickets", "");
    w.check("public", private, "", "");
}

#[test]
fn under_ignores_what_the_person_cannot_read() {
    let w = World::new();
    w.tag("~lucas", "secret", &["brazil"]);
    w.put("secret", "movies");
    w.check("~lucas", "under:movies", "alien brazil secret", "");
    w.check("public", "under:movies", "alien", "");
}

#[test]
fn malformed_queries() {
    let w = World::new();
    w.tag("~lucas", "secret", &["brazil"]);
    w.query("~lucas", "mine", "under:secret");
    w.query("public", "ours", "not under:secret");
    w.open_query("public", "other", "not under:ours");
    w.put("other", "movies");
    assert!(!w.is_malformed("~lucas", "under:mine"));
    assert!(w.is_malformed("public", "under:ours"));
    assert!(w.is_malformed("public", "under:other"));
    w.check("public", "under:movies", "alien other", "");
}

#[test]
fn trash() {
    let w = World::new();
    w.run(
        "UPDATE object SET trashed = '2026-02-01' WHERE title = ?",
        "alien",
    );
    w.check("public", "under:movies", "", "");
    w.run(
        "UPDATE object SET trashed = '2026-02-01' WHERE title = ?",
        "movies",
    );
    assert!(w.is_malformed("public", "under:movies"));
}

#[test]
fn dates_exclude_the_day_itself() {
    let w = World::new();
    w.check("public", "after:2026-01-01", "", "");
    w.check("public", "kind:tag before:2026-01-02", "movies", "");
    w.check("public", "after:1y kind:tag", "movies", "");
    w.check("public", "after:6m", "", "");
}

#[test]
fn long_formula() {
    let w = World::new();
    let formula = "kind:tag ".repeat(crate::formula::MAX_LENGTH / 9);
    w.check("public", &formula, "movies", "");
}

/// Updating the graph after a change is the same as loading it again.
#[test]
fn updates() {
    let w = World::new();
    w.tag("@cinema", "watched", &["alien", "brazil"]);
    w.open_query("public", "unseen", "kind:bookmark not under:movies");
    w.query("~peio", "seen", "under:watched");
    let [alien, movies, watched] = ["alien", "movies", "watched"].map(|title| w.id(title));
    let group: Person = "@cinema".parse().unwrap();
    let today = date(2026, 12, 31);
    let load = || w.change(|db| Graph::load(db, today));
    let graph = RefCell::new(load());
    let check = |change: &dyn Fn(&Transaction, &Graph) -> rusqlite::Result<()>| {
        let changes = w.change(|db| {
            change(db, &graph.borrow())?;
            db.changes()
        });
        graph.borrow_mut().update(changes);
        let expected = load();
        assert_eq!(*graph.borrow(), expected);
    };
    let edit = |id: Id, edit: &dyn Fn(&mut Object)| {
        check(&|db, graph| {
            let mut object = graph.objects[&id].object.clone();
            edit(&mut object);
            store::replace(db, id, &object, "")
        });
    };

    check(&|db, _| store::set_groups(db, "peio", slice::from_ref(&group)));
    check(&|db, _| store::remove_tagging(db, movies, alien));
    check(&|db, _| store::add_tagging(db, movies, watched, "lucas", today));
    edit(alien, &|it| {
        it.owner = group.clone();
        it.readers = vec![Person::Public];
        it.content = Content::Bookmark {
            url: "https://example.org/alien".parse().unwrap(),
        };
    });
    edit(alien, &|it| it.readers.clear());
    edit(w.id("unseen"), &|it| {
        let (key, formula) = ("rest".parse().unwrap(), w.formula("child:movies"));
        it.content = Content::Query {
            key,
            formula,
            open: false,
        };
    });
    // One takes the name of the other in the same change.
    check(&|db, graph| {
        let [mut old, mut new] = [movies, watched].map(|id| graph.objects[&id].object.clone());
        old.content = Content::Tag {
            key: "old".parse().unwrap(),
        };
        store::replace(db, movies, &old, "")?;
        new.owner = Person::Public;
        new.content = Content::Tag {
            key: "movies".parse().unwrap(),
        };
        store::replace(db, watched, &new, "")
    });
    for trashed in [true, false] {
        for id in [alien, watched] {
            check(&|db, _| store::set_trashed(db, id, trashed));
        }
    }
    check(&|db, graph| {
        let copy = graph.objects[&alien].object.clone();
        store::add(db, &copy, "").map(|_| ())
    });
    check(&|db, _| store::set_groups(db, "peio", &[]));
    // A tag, and something tagged.
    for id in [watched, alien] {
        check(&|db, _| store::set_trashed(db, id, true));
        check(&|db, _| store::delete(db, id));
    }
}

/// Otherwise, a query that mentions a deleted tag could then mean something else.
#[test]
fn ids_are_not_used_again() {
    let w = World::new();
    w.tag("public", "last", &[]);
    let last = w.id("last");
    w.change(|db| store::delete(db, last));
    w.tag("public", "new", &[]);
    assert!(w.id("new") > last);
}
