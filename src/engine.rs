//! Finds the results of queries. The rules are in docs/semantics.md, which should
//! be read first.
//!
//! A formula is translated to a condition in SQL, and SQLite does the work. For
//! example, `kind:tag and under:movies` becomes, when `movies` has the id 12:
//!
//! ```sql
//! WITH RECURSIVE under0(id) AS (
//!   SELECT target FROM tagging WHERE tag = 12
//!   UNION SELECT target FROM under0 JOIN tagging ON tag = under0.id ...
//! )
//! SELECT id FROM object
//! WHERE <readable> AND (kind = 'tag' AND id IN (SELECT id FROM under0))
//! ```
//!
//! A search can depend on saved queries, and there are two ways to run them:
//!
//! - Usually, they are included in the same SQL query: see `run_at_once`.
//! - SQLite refuses loops, when a query depends on its own results. Then, we run
//!   each query many times, and keep their results in a temporary table until
//!   nothing changes: see `run_in_rounds`. This also works without a loop, but
//!   is slower.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use rusqlite::{OptionalExtension, Row, Transaction, params_from_iter, types::Value};

use crate::{
    formula::{Condition, Expr, Formula},
    model::{Id, Person},
    store,
};

/// What a search finds, limited to what the person searching can read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub results: Vec<Id>,
    /// Objects for which the formula contradicts itself. They aren't results.
    pub undecided: Vec<Id>,
}

/// Why a search has no answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The formula mentions something that doesn't exist, that the person can't
    /// read, or that is itself malformed.
    #[error("this mentions something that doesn't exist, or a broken query")]
    Malformed,
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

/// A formula to run, with the rights of someone: a saved query, or the search.
struct Query {
    /// Everyone that its owner counts as.
    identities: Vec<Person>,
    formula: Formula,
    /// Does `under:` add its results to the tags it's under?
    open: bool,
}

/// The queries that a search may need. They are sorted by id only so that the SQL
/// is always the same.
type Queries = BTreeMap<Id, Query>;

/// The search is treated like the saved queries, with an id that none has.
const SEARCH: Id = 0;

/// With more open queries, we run in rounds. SQLite refuses a `UNION` of more than
/// 500 parts, and [`run_at_once`] has one part for each.
const MAX_OPEN_AT_ONCE: usize = 400;

/// What satisfies a formula, among what `person` can read.
///
/// This makes several requests to the database. They are in a transaction, so that
/// they all see it in the same state.
pub fn search(
    db: &Transaction,
    today: Date,
    person: &Person,
    formula: &Formula,
) -> Result<Answer, Error> {
    let search = Query {
        identities: store::identities(db, person)?,
        formula: formula.clone(),
        open: false,
    };
    let mut queries = load(db, search)?;
    remove_malformed(db, &mut queries)?;
    if !queries.contains_key(&SEARCH) {
        return Err(Error::Malformed);
    }
    Ok(
        if may_loop(&queries) || open_queries(&queries).count() > MAX_OPEN_AT_ONCE {
            run_in_rounds(db, today, &queries)?
        } else {
            run_at_once(db, today, &queries)?
        },
    )
}

/// Loads the queries that the search may depend on.
fn load(db: &Transaction, search: Query) -> rusqlite::Result<Queries> {
    let mut by_id =
        db.prepare("SELECT owner, formula, open FROM object WHERE id = ? AND kind = 'query'")?;
    let mut open_ids =
        db.prepare("SELECT id FROM object WHERE kind = 'query' AND open AND trashed IS NULL")?;

    let mut queries = Queries::new();
    let mut to_visit = vec![(SEARCH, search)];
    while let Some((id, query)) = to_visit.pop() {
        let (mut needed, uses_under) = mentions(&query.formula);
        if uses_under {
            // We don't know yet which ones it will meet.
            for open in open_ids.query_map([], |row| row.get(0))? {
                needed.insert(open?);
            }
        }
        queries.insert(id, query);
        for id in needed {
            if queries.contains_key(&id) {
                continue;
            }
            let read = |row: &Row| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
            // Nothing is found if it's a tag.
            if let Some((owner, formula, open)) = by_id.query_row([id], read).optional()? {
                let identities = store::identities(db, &owner)?;
                let query = Query {
                    identities,
                    formula,
                    open,
                };
                to_visit.push((id, query));
            }
        }
    }
    Ok(queries)
}

/// The tags and queries that a formula mentions, and whether it uses `under:`.
fn mentions(formula: &Formula) -> (BTreeSet<Id>, bool) {
    let (mut ids, mut uses_under) = (BTreeSet::new(), false);
    formula.for_each(&mut |condition| match condition {
        Condition::Under(id) => {
            ids.insert(*id);
            uses_under = true;
        }
        Condition::Child(id) => {
            ids.insert(*id);
        }
        _ => {}
    });
    (ids, uses_under)
}

/// Removes the queries that mention something their owner can't read, then those
/// that mention a removed one.
fn remove_malformed(db: &Transaction, queries: &mut Queries) -> rusqlite::Result<()> {
    let mut malformed = BTreeSet::new();
    for (&id, query) in &*queries {
        for mentioned in mentions(&query.formula).0 {
            if !store::can_read(db, &query.identities, mentioned)? {
                malformed.insert(id);
            }
        }
    }
    loop {
        queries.retain(|id, _| !malformed.contains(id));
        let new: Vec<Id> = (queries.iter())
            .filter(|(_, query)| !mentions(&query.formula).0.is_disjoint(&malformed))
            .map(|(&id, _)| id)
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        malformed.extend(new);
    }
}

/// Could a query depend on its own results? This is cautious: we suppose that
/// `under:` always meets all the open queries.
fn may_loop(queries: &Queries) -> bool {
    let mut remaining: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
    for (&id, query) in queries {
        let (mut needed, uses_under) = mentions(&query.formula);
        if uses_under {
            needed.extend(open_queries(queries));
        }
        needed.retain(|id| queries.contains_key(id));
        remaining.insert(id, needed);
    }
    // Remove those that don't need another one, until there are only loops left.
    loop {
        let before = remaining.len();
        let ids: BTreeSet<Id> = remaining.keys().copied().collect();
        remaining.retain(|_, needed| !needed.is_disjoint(&ids));
        if remaining.len() == before {
            return before > 0;
        }
    }
}

fn open_queries(queries: &Queries) -> impl Iterator<Item = Id> {
    queries.iter().filter(|(_, q)| q.open).map(|(&id, _)| id)
}

/// Runs everything in a single SQL query, if there is no loop. There, the results
/// of the saved query 12 are named `results12`.
fn run_at_once(db: &Transaction, today: Date, queries: &Queries) -> rusqlite::Result<Answer> {
    let mut sql = Sql::new(db, today, queries);
    for (id, query) in queries {
        let select = sql.select(query, Source::Named)?;
        sql.definitions
            .push(format!("results{id}(id) AS MATERIALIZED ({select})"));
    }
    let open: Vec<_> = open_queries(queries)
        .map(|id| format!("SELECT {id}, id FROM results{id}"))
        .collect();
    if !open.is_empty() {
        let all = open.join(" UNION ALL ");
        sql.definitions
            .push(format!("open_results(query, id) AS MATERIALIZED ({all})"));
    }
    let text = sql.finish(&format!("SELECT id FROM results{SEARCH} ORDER BY id"));
    let results = db
        .prepare(&text)?
        .query_map(params_from_iter(sql.params), |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(Answer {
        results,
        undecided: vec![],
    })
}

/// Which results a formula should use for the queries it depends on.
#[derive(Clone, Copy)]
enum Source {
    /// Those defined in the same SQL query, by [`run_at_once`].
    Named,
    /// Those stored by [`run_in_rounds`].
    Stored(Side),
}

/// During [`run_in_rounds`], we know two sets of results for each query, which get
/// closer to each other. The real results are between the two.
#[derive(Clone, Copy)]
enum Side {
    /// Results for sure. There may be others.
    Certain,
    /// Everything that may be a result.
    Possible,
}

impl Source {
    /// What to use inside a `not`. When looking for what is certain, we can only
    /// exclude an object if it's not even possible, and the other way around.
    fn inside_not(self) -> Self {
        match self {
            Self::Named => Self::Named,
            Self::Stored(Side::Certain) => Self::Stored(Side::Possible),
            Self::Stored(Side::Possible) => Self::Stored(Side::Certain),
        }
    }
}

/// Runs each query many times, starting from nothing being certain:
///
/// 1. find what is possible, by excluding only what is certain;
/// 2. find what is certain, by excluding all that is possible.
///
/// Each round, more is certain and less is possible, until nothing changes. The
/// difference is then undecided, like the results of `foo := not under:foo`.
///
/// This is the *alternating fixpoint*, for the well-founded semantics.
fn run_in_rounds(db: &Transaction, today: Date, queries: &Queries) -> rusqlite::Result<Answer> {
    const CERTAIN: i64 = Side::Certain as i64;
    const POSSIBLE: i64 = Side::Possible as i64;
    // Temporary tables are private to the connection, and SQLite moves them to the
    // disk if they become large.
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS result (
           side INTEGER, query INTEGER, id INTEGER, PRIMARY KEY (side, query, id)
         ) WITHOUT ROWID;
         DELETE FROM temp.result;",
    )?;
    let mut count = db.prepare("SELECT count(*) FROM temp.result WHERE side = ?")?;
    let mut count = |side: i64| count.query_row([side], |row| row.get::<_, i64>(0));
    loop {
        let before = count(CERTAIN)?;
        // Excluding more than before leaves less, so start again from nothing.
        db.execute("DELETE FROM temp.result WHERE side = ?", [POSSIBLE])?;
        add_results(db, today, queries, Side::Possible)?;
        // Excluding less than before leaves more, so what is certain remains so.
        add_results(db, today, queries, Side::Certain)?;
        let certain = count(CERTAIN)?;
        // What is certain is also possible, so comparing the sizes is enough.
        if certain == before || certain == count(POSSIBLE)? {
            break;
        }
    }

    let ids = |sql: &str| {
        db.prepare(sql)?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<Id>>>()
    };
    let results =
        |side| format!("SELECT id FROM temp.result WHERE side = {side} AND query = {SEARCH}");
    let (certain, possible) = (results(CERTAIN), results(POSSIBLE));
    Ok(Answer {
        results: ids(&format!("{certain} ORDER BY id"))?,
        undecided: ids(&format!("{possible} EXCEPT {certain} ORDER BY id"))?,
    })
}

/// Runs all the queries and stores their results, again and again until there is
/// no new one. The other side doesn't change, so results are only ever added, and
/// this ends.
fn add_results(
    db: &Transaction,
    today: Date,
    queries: &Queries,
    side: Side,
) -> rusqlite::Result<()> {
    let mut statements = Vec::new();
    for (id, query) in queries {
        let mut sql = Sql::new(db, today, queries);
        let select = sql.select(query, Source::Stored(side))?;
        let side = side as i64;
        let text = sql.finish(&format!(
            "INSERT OR IGNORE INTO temp.result SELECT {side}, {id}, id FROM ({select})"
        ));
        statements.push((db.prepare(&text)?, sql.params));
    }
    loop {
        let mut added = 0;
        for (statement, params) in &mut statements {
            added += statement.execute(params_from_iter(&*params))?;
        }
        if added == 0 {
            return Ok(());
        }
    }
}

/// An SQL query being written. Its functions return pieces of SQL, and add what
/// these need to `definitions` and `params`.
///
/// All that comes from users must go through [`Sql::param`]. Only numbers are
/// written directly in the text.
struct Sql<'a> {
    db: &'a Transaction<'a>,
    today: Date,
    queries: &'a Queries,
    /// The `name(id) AS (SELECT ...)` to put at the start.
    definitions: Vec<String>,
    params: Vec<Value>,
}

impl<'a> Sql<'a> {
    fn new(db: &'a Transaction<'a>, today: Date, queries: &'a Queries) -> Self {
        Self {
            db,
            today,
            queries,
            definitions: vec![],
            params: vec![],
        }
    }

    /// Refers to a value, which is given to SQLite separately from the text.
    fn param(&mut self, value: impl Into<Value>) -> String {
        self.params.push(value.into());
        format!("?{}", self.params.len())
    }

    /// The full text, with the definitions before `body`.
    fn finish(&self, body: &str) -> String {
        if self.definitions.is_empty() {
            body.to_owned()
        } else {
            format!("WITH RECURSIVE {}\n{body}", self.definitions.join(",\n"))
        }
    }

    /// The condition for a row of `object` to be readable.
    fn readable(&mut self, identities: &[Person]) -> String {
        let params: Vec<_> = (identities.iter())
            .map(|person| self.param(person.to_string()))
            .collect();
        store::readable(&params)
    }

    /// Selects the results of `query`.
    fn select(&mut self, query: &Query, source: Source) -> rusqlite::Result<String> {
        let readable = self.readable(&query.identities);
        let condition = self.condition(query, &query.formula, source)?;
        Ok(format!(
            "SELECT id FROM object WHERE {readable} AND {condition}"
        ))
    }

    /// The condition for a row of `object` to satisfy `formula`, which is `query`'s
    /// or a part of it.
    fn condition(
        &mut self,
        query: &Query,
        formula: &Formula,
        source: Source,
    ) -> rusqlite::Result<String> {
        let condition = match formula {
            Expr::Not(a) => {
                let a = self.condition(query, a, source.inside_not())?;
                return Ok(format!("NOT {a}"));
            }
            Expr::And(a, b) => {
                let a = self.condition(query, a, source)?;
                let b = self.condition(query, b, source)?;
                return Ok(format!("({a} AND {b})"));
            }
            Expr::Or(a, b) => {
                let a = self.condition(query, a, source)?;
                let b = self.condition(query, b, source)?;
                return Ok(format!("({a} OR {b})"));
            }
            Expr::Is(condition) => condition,
        };
        // The address is NULL if it's not a bookmark, but `url_matches` accepts it.
        // The other columns are never NULL, so `NOT` always means the opposite.
        let (column, value) = match condition {
            Condition::Under(id) => {
                let under = self.under(query, *id, source);
                return Ok(format!("object.id IN (SELECT id FROM {under})"));
            }
            Condition::Child(id) => {
                return Ok(format!("object.id IN ({})", self.children(*id, source)));
            }
            Condition::ReadableBy(person) => {
                let identities = store::identities(self.db, person)?;
                return Ok(self.readable(&identities));
            }
            Condition::Url(prefix) => {
                let host = self.param(prefix.host.clone());
                let path = self.param(prefix.path.clone());
                return Ok(format!("url_matches({host}, {path}, object.url)"));
            }
            Condition::Kind(kind) => ("kind =", kind.to_string()),
            Condition::Before(when) => ("created <", when.date(self.today).to_string()),
            Condition::After(when) => ("created >", when.date(self.today).to_string()),
            Condition::CreatedBy(user) => ("creator =", user.clone()),
            Condition::OwnedBy(person) => ("owner =", person.to_string()),
        };
        Ok(format!("object.{column} {}", self.param(value)))
    }

    /// Selects what a tag or query directly contains.
    fn children(&self, id: Id, source: Source) -> String {
        if !self.queries.contains_key(&id) {
            return format!("SELECT target FROM tagging WHERE tag = {id}");
        }
        match source {
            Source::Named => format!("SELECT id FROM results{id}"),
            Source::Stored(side) => {
                let side = side as i64;
                format!("SELECT id FROM temp.result WHERE side = {side} AND query = {id}")
            }
        }
    }

    /// Defines what is under `start` for the owner of `query`, and returns its name.
    ///
    /// SQLite runs a recursive definition until it finds no new row, and `UNION`
    /// ignores the ones already found. So tags that contain each other are fine.
    ///
    /// `CROSS JOIN` means the same as `JOIN`, but SQLite then keeps our order: start
    /// from what was just found. Otherwise, it can start from the results of all the
    /// open queries, again for each object, which is hundreds of times slower.
    fn under(&mut self, query: &Query, start: Id, source: Source) -> String {
        let name = format!("under{}", self.definitions.len());
        let children = self.children(start, source);
        // Tags and queries are only opened if the person can read them.
        let readable = self.readable(&query.identities);
        let mut definition = format!(
            "{name}(id) AS (\n  {children}\n  \
             UNION SELECT tagging.target FROM {name} CROSS JOIN object USING (id) \
             CROSS JOIN tagging ON tagging.tag = object.id WHERE {readable}"
        );
        let open: Vec<_> = open_queries(self.queries)
            .map(|id| id.to_string())
            .collect();
        if !open.is_empty() {
            let open = open.join(", ");
            let results = match source {
                Source::Named => "open_results".to_owned(),
                Source::Stored(side) => {
                    let side = side as i64;
                    format!("(SELECT query, id FROM temp.result WHERE side = {side})")
                }
            };
            // Checking first that it's an open query avoids reading all the results
            // for every other object.
            definition += &format!(
                "\n  UNION SELECT open.id FROM {name} CROSS JOIN object USING (id) \
                 CROSS JOIN {results} AS open ON open.query = object.id \
                 WHERE {name}.id IN ({open}) AND {readable}"
            );
        }
        self.definitions.push(definition + ")");
        name
    }
}

#[cfg(test)]
mod tests {
    //! The examples of docs/semantics.md, then the permissions.

    use jiff::civil::date;
    use rusqlite::Connection;

    use super::*;
    use crate::model::{Content, Object};

    /// Objects are identified by their title. Tags and queries also have it as key.
    struct World(Connection);

    impl World {
        /// Three public bookmarks. Only Alien is tagged with `movies`.
        fn new() -> Self {
            let world = Self(store::open_in_memory().unwrap());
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
}
