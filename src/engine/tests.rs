//! The examples of docs/semantics.md, then the permissions.

use jiff::civil::date;
use r2d2::PooledConnection;
use r2d2_sqlite::SqliteConnectionManager;

use super::*;
use crate::{
    formula::Condition,
    model::{Content, Object},
    store,
};

/// Objects are identified by their title. Tags and queries also have it as key.
struct World(PooledConnection<SqliteConnectionManager>);

impl World {
    /// Three public bookmarks. Only Alien is tagged with `movies`.
    fn new() -> Self {
        let world = Self(store::open_in_memory().unwrap().get().unwrap());
        for title in ["alien", "brazil", "casablanca"] {
            world.bookmark("g:public", title);
        }
        world.tag("g:public", "movies", &["alien"]);
        world
    }

    fn change<T>(&self, f: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> T {
        let transaction = self.0.unchecked_transaction().unwrap();
        let result = f(&transaction).unwrap();
        transaction.commit().unwrap();
        result
    }

    fn add(&self, owner: &str, title: &str, content: Content) {
        let object = Object {
            title: title.into(),
            description: String::new(),
            owner: owner.parse().unwrap(),
            readers: vec![],
            creator: "lucas".into(),
            created: date(2026, 1, 1),
            content,
        };
        self.change(|db| store::add(db, &object));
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

    fn search(&self, person: &str, formula: &str) -> Result<Answer, Error> {
        let (person, formula) = (person.parse().unwrap(), self.formula(formula));
        self.change(|db| Ok(search(db, date(2026, 12, 31), &person, &formula)))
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
        matches!(self.search(person, formula), Err(Error::Malformed))
    }
}

#[test]
fn hierarchy() {
    let w = World::new();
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
fn open_and_closed_queries() {
    let w = World::new();
    w.query("g:public", "closed", "url:brazil.org");
    w.open_query("g:public", "open", "url:casablanca.org");
    w.put("closed", "movies");
    w.put("open", "movies");
    w.check("g:public", "child:movies", "alien closed open", "");
    w.check(
        "g:public",
        "under:movies",
        "alien casablanca closed open",
        "",
    );
    for condition in ["child", "under"] {
        w.check("g:public", &format!("{condition}:closed"), "brazil", "");
        w.check("g:public", &format!("{condition}:open"), "casablanca", "");
    }
}

#[test]
fn loop_without_exclusion() {
    let w = World::new();
    w.query("g:public", "foo", "under:foo");
    w.check("g:public", "under:foo", "", "");
    w.query("g:public", "a", "url:alien.org");
    w.query("g:public", "b", "url:brazil.org or child:a");
    w.set("a", "url:alien.org or child:b");
    w.check("g:public", "child:a", "alien brazil", "");
    w.check("g:public", "child:b", "alien brazil", "");
}

#[test]
fn query_that_excludes_itself() {
    let w = World::new();
    w.query("g:public", "foo", "kind:tag");
    w.set("foo", "not under:foo");
    let all = "alien brazil casablanca movies foo";
    w.check("g:public", "under:foo", "", all);
    w.check("g:public", "not under:foo", "", all);
}

#[test]
fn query_that_excludes_its_tag() {
    let w = World::new();
    let formula = "kind:bookmark not under:movies";
    w.query("g:public", "other", formula);
    w.put("other", "movies");
    w.check("g:public", "child:other", "brazil casablanca", "");
    w.check("g:public", "under:movies", "alien other", "");

    let w = World::new();
    w.open_query("g:public", "other", formula);
    w.put("other", "movies");
    let undecided = "brazil casablanca";
    w.check("g:public", "child:other", "", undecided);
    w.check("g:public", "under:movies", "alien other", undecided);
    // Only depends on what is tagged, so there is no contradiction.
    w.set("other", "kind:bookmark not child:movies");
    w.check("g:public", "child:other", "brazil casablanca", "");
}

#[test]
fn queries_that_exclude_each_other() {
    let w = World::new();
    w.query("g:public", "p", "kind:tag");
    w.query("g:public", "q", "url:brazil.org not child:p");
    w.set("p", "url:brazil.org not child:q");
    w.check("g:public", "child:p", "", "brazil");
    w.check("g:public", "child:q", "", "brazil");
}

#[test]
fn queries_run_as_their_owner() {
    let w = World::new();
    w.0.execute("INSERT INTO membership VALUES ('peio', 'g:cinema')", [])
        .unwrap();
    w.bookmark("u:lucas", "diary");
    w.bookmark("g:cinema", "tickets");
    w.query("u:lucas", "all", "kind:bookmark");
    w.run(
        "INSERT INTO reader SELECT id, 'g:public' FROM object WHERE title = ?",
        "all",
    );
    // Lucas isn't in the group, and Peio can't read the diary.
    w.check("u:lucas", "child:all", "alien brazil casablanca diary", "");
    w.check("u:peio", "child:all", "alien brazil casablanca", "");
    w.check("u:peio", "owned-by:g:cinema", "tickets", "");
    let private = "readable-by:u:peio not readable-by:g:public";
    w.check("u:peio", private, "tickets", "");
    w.check("g:public", private, "", "");
}

#[test]
fn under_ignores_what_the_person_cannot_read() {
    let w = World::new();
    w.tag("u:lucas", "secret", &["brazil"]);
    w.put("secret", "movies");
    w.check("u:lucas", "under:movies", "alien brazil secret", "");
    w.check("g:public", "under:movies", "alien", "");
}

#[test]
fn malformed_queries() {
    let w = World::new();
    w.tag("u:lucas", "secret", &["brazil"]);
    w.query("u:lucas", "mine", "under:secret");
    w.query("g:public", "ours", "not under:secret");
    w.open_query("g:public", "other", "not under:ours");
    w.put("other", "movies");
    assert!(!w.is_malformed("u:lucas", "under:mine"));
    assert!(w.is_malformed("g:public", "under:ours"));
    assert!(w.is_malformed("g:public", "under:other"));
    w.check("g:public", "under:movies", "alien other", "");
}

#[test]
fn trash() {
    let w = World::new();
    w.run(
        "UPDATE object SET trashed = '2026-02-01' WHERE title = ?",
        "alien",
    );
    w.check("g:public", "under:movies", "", "");
    w.run(
        "UPDATE object SET trashed = '2026-02-01' WHERE title = ?",
        "movies",
    );
    assert!(w.is_malformed("g:public", "under:movies"));
}

#[test]
fn dates_exclude_the_day_itself() {
    let w = World::new();
    w.check("g:public", "after:2026-01-01", "", "");
    w.check("g:public", "kind:tag before:2026-01-02", "movies", "");
    w.check("g:public", "after:1y kind:tag", "movies", "");
    w.check("g:public", "after:6m", "", "");
}

#[test]
fn long_formula() {
    let w = World::new();
    let formula = "kind:tag ".repeat(crate::formula::MAX_LENGTH / 9);
    w.check("g:public", &formula, "movies", "");
}

#[test]
fn loops_are_only_suspected_where_they_can_be() {
    let w = World::new();
    let may_loop = |formula: &str| {
        let queries = Queries::load(&w.0, &Person::Public, &w.formula(formula));
        queries.unwrap().unwrap().may_loop()
    };
    w.tag("g:public", "todo", &[]);
    w.tag("g:public", "done", &["alien"]);
    w.open_query("g:public", "rest", "kind:bookmark not under:done");
    w.put("rest", "todo");
    assert!(!may_loop("under:todo"));
    w.check("g:public", "under:todo", "brazil casablanca rest", "");
    // Now, "rest" excludes its own results. Other tags are not affected.
    w.put("todo", "done");
    assert!(may_loop("under:todo"));
    assert!(!may_loop("under:movies"));
    // This one returns "todo", so it leads to "rest" as well.
    w.open_query("g:public", "tags", "kind:tag");
    w.put("tags", "movies");
    assert!(may_loop("under:movies"));
}
