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
            world.bookmark("public", title);
        }
        world.tag("public", "movies", &["alien"]);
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

    fn search(&self, person: &str, formula: &str) -> Option<Answer> {
        let (person, formula) = (person.parse().unwrap(), self.formula(formula));
        self.change(|db| search(db, date(2026, 12, 31), &person, &formula))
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

#[test]
fn loops_are_only_suspected_where_they_can_be() {
    let w = World::new();
    let may_loop = |formula: &str| {
        let queries = Queries::load(&w.0, &Person::Public, &w.formula(formula));
        queries.unwrap().unwrap().may_loop()
    };
    w.tag("public", "todo", &[]);
    w.tag("public", "done", &["alien"]);
    w.open_query("public", "rest", "kind:bookmark not under:done");
    w.put("rest", "todo");
    assert!(!may_loop("under:todo"));
    w.check("public", "under:todo", "brazil casablanca rest", "");
    // Now, "rest" excludes its own results. Other tags are not affected.
    w.put("todo", "done");
    assert!(may_loop("under:todo"));
    assert!(!may_loop("under:movies"));
    // This one returns "todo", so it leads to "rest" as well.
    w.open_query("public", "tags", "kind:tag");
    w.put("tags", "movies");
    assert!(may_loop("under:movies"));
}

/// A generator of numbers, always the same ones: xorshift.
struct Random(u64);

impl Random {
    fn below(&mut self, max: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % max as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    fn formula(&mut self, depth: usize) -> String {
        match self.below(if depth == 0 { 6 } else { 10 }) {
            0..3 => format!("under:{}", self.pick(&CONTAINERS)),
            3..5 => format!("child:{}", self.pick(&CONTAINERS)),
            5 => self
                .pick(&["kind:bookmark", "kind:tag", "url:alien.org"])
                .into(),
            6..8 => format!("not ({})", self.formula(depth - 1)),
            n => {
                let operator = if n == 8 { "and" } else { "or" };
                let (a, b) = (self.formula(depth - 1), self.formula(depth - 1));
                format!("({a}) {operator} ({b})")
            }
        }
    }
}

const PEOPLE: [&str; 3] = ["public", "~lucas", "~peio"];
const QUERIES: [&str; 4] = ["q1", "q2", "q3", "q4"];
const CONTAINERS: [&str; 7] = ["movies", "t1", "t2", "q1", "q2", "q3", "q4"];

/// Only looking at an object and what is above it gives the same as looking at
/// everything, even with loops, contradictions, and things that some can't see.
#[test]
fn search_among_is_exact() {
    let mut undecided = 0;
    for seed in 1..=60 {
        let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let world = World::new();
        for tag in ["t1", "t2"] {
            world.tag(random.pick(&PEOPLE), tag, &[]);
        }
        for query in QUERIES {
            world.query(random.pick(&PEOPLE), query, "kind:tag");
        }
        for query in QUERIES {
            world.set(query, &random.formula(2));
            if random.below(3) > 0 {
                world.run("UPDATE object SET open = 1 WHERE title = ?", query);
            }
        }
        for _ in 0..10 {
            let target = random.pick(&[&CONTAINERS[..], &["alien", "brazil"]].concat());
            world.put(target, random.pick(&["movies", "t1", "t2"]));
        }

        let db = world.0.unchecked_transaction().unwrap();
        let (today, person) = (date(2026, 1, 1), random.pick(&PEOPLE).parse().unwrap());
        for title in CONTAINERS.iter().chain(&["alien", "brazil", "casablanca"]) {
            let above = all_above(&db, world.id(title)).unwrap();
            for query in QUERIES {
                let formula = Formula::Is(Condition::Child(world.id(query)));
                let fast = search_among(&db, today, &person, &formula, &above).unwrap();
                let mut full = search(&db, today, &person, &formula).unwrap();
                if let Some(answer) = &mut full {
                    answer.results.retain(|id| above.contains(id));
                    answer.undecided.retain(|id| above.contains(id));
                    undecided += answer.undecided.len();
                }
                assert_eq!(fast, full, "{query} for {title}, with the seed {seed}");
            }
        }
    }
    assert!(undecided > 0, "contradictions must be tested too");
}
