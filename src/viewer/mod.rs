//! What someone can see of the catalogue.
//!
//! Pages must read everything through [`Viewer`], which leaves out what the person
//! can't read. Nothing they can't see should appear, not even in a count.

mod roots;

use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
};

use jiff::civil::Date;
use rusqlite::{Result, ToSql, Transaction, params_from_iter};

use crate::{
    engine::{self, Answer},
    formula::{Formula, SyntaxError},
    model::{Id, Name, Object, Person},
    store::{self, Entry},
};

/// Someone looking at the catalogue. All that they see in one page comes from the
/// same transaction, so it's consistent.
pub struct Viewer<'a> {
    pub(crate) db: &'a Transaction<'a>,
    pub person: Person,
    identities: Vec<Person>,
    pub today: Date,
}

impl<'a> Viewer<'a> {
    pub fn new(db: &'a Transaction, person: Person, today: Date) -> Result<Self> {
        let identities = store::identities(db, &person)?;
        Ok(Self {
            db,
            person,
            identities,
            today,
        })
    }

    /// The condition in SQL for an object to be readable. Its parameters are the
    /// identities, and must come first.
    fn readable(&self) -> String {
        let names = (1..=self.identities.len()).map(|i| format!("?{i}"));
        store::readable(&names.collect::<Vec<_>>())
    }

    /// The objects that satisfy a condition in SQL, where each `?` stands for one of
    /// the `params`. An order can follow the condition.
    fn select(&self, condition: &str, params: &[&dyn ToSql]) -> Result<Vec<Entry>> {
        let condition = format!("{} AND {condition}", self.readable());
        let identities = self.identities.iter().map(|person| person as &dyn ToSql);
        let params = params_from_iter(identities.chain(params.iter().copied()));
        store::select(self.db, &condition, params)
    }

    /// Everyone that this person counts as. See [`store::identities`].
    pub fn identities(&self) -> &[Person] {
        &self.identities
    }

    /// Does this person belong to the owner? This is needed to change an object, and
    /// to add a tag to something. In any case, visitors can't change anything.
    pub fn can_change(&self, object: &Object) -> bool {
        self.person.is_user() && self.identities.contains(&object.owner)
    }

    pub fn get(&self, id: Id) -> Result<Option<Entry>> {
        Ok(self.select("id = ?", &[&id])?.pop())
    }

    /// Part of these objects, once sorted: tags, then queries, then bookmarks from
    /// the most recent.
    pub fn sorted(&self, ids: &[Id], offset: usize, limit: usize) -> Result<Vec<Entry>> {
        let ids = serde_json::to_string(ids).expect("numbers can always be written");
        self.select(
            "id IN (SELECT value FROM json_each(?))
             ORDER BY kind = 'bookmark', kind = 'query',
               CASE kind WHEN 'bookmark' THEN created END DESC,
               CASE kind WHEN 'bookmark' THEN id END DESC,
               title COLLATE NOCASE, id
             LIMIT ? OFFSET ?",
            &[&ids, &(limit as i64), &(offset as i64)],
        )
    }

    pub fn latest_bookmarks(&self, limit: usize) -> Result<Vec<Entry>> {
        self.select(
            "kind = 'bookmark' ORDER BY created DESC, id DESC LIMIT ?",
            &[&(limit as i64)],
        )
    }

    /// All of them, from the most recent.
    pub fn bookmarks(&self) -> Result<Vec<Entry>> {
        self.select("kind = 'bookmark' ORDER BY created DESC, id DESC", &[])
    }

    /// The tags of an object.
    pub fn tags_of(&self, id: Id) -> Result<Vec<Entry>> {
        self.select(
            "id IN (SELECT tag FROM tagging WHERE target = ?) ORDER BY title COLLATE NOCASE, id",
            &[&id],
        )
    }

    /// The bookmarks with this address, except one of them.
    pub fn same_address(&self, except: Option<Id>, url: &str) -> Result<Vec<Entry>> {
        self.select("url = ? AND id IS NOT ? ORDER BY id", &[&url, &except])
    }

    pub fn tags_and_queries(&self) -> Result<Vec<Entry>> {
        self.select("kind <> 'bookmark' ORDER BY key, id", &[])
    }

    /// The people that appear on objects. Some may not be able to log in any more.
    pub fn people(&self) -> Result<BTreeSet<String>> {
        let readable = self.readable();
        let mut people = self.db.prepare_cached(&format!(
            "SELECT owner FROM object WHERE {readable}
             UNION SELECT '~' || creator FROM object WHERE {readable}
             UNION SELECT person FROM reader JOIN object ON id = reader.object WHERE {readable}"
        ))?;
        people
            .query_map(params_from_iter(&self.identities), |row| row.get(0))?
            .collect()
    }

    /// Where to start browsing. See `roots.rs`.
    pub fn top_tags(&self) -> Result<Vec<Entry>> {
        let tags = self.select("kind = 'tag' ORDER BY title COLLATE NOCASE, id", &[])?;
        let ids: Vec<Id> = tags.iter().map(|tag| tag.id).collect();
        let taggings: Vec<(Id, Id)> = self
            .db
            .prepare_cached(
                "SELECT tag, target FROM tagging JOIN object ON id = target WHERE kind = 'tag'",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_>>()?;
        let roots = roots::roots(&ids, &taggings);
        Ok(tags
            .into_iter()
            .filter(|tag| roots.contains(&tag.id))
            .collect())
    }

    /// The tag or query with this name. A short name means one's own, or else a
    /// public one.
    pub fn find(&self, name: &Name) -> Result<Option<Id>> {
        store::find(self.db, &self.person, name)
    }

    /// Reads a formula typed by this person.
    pub fn parse(&self, text: &str) -> Result<std::result::Result<Formula, SyntaxError>> {
        // `Formula::parse` doesn't know about errors of the database.
        let failure = Cell::new(None);
        let formula = Formula::parse(text, &self.person, |name| {
            self.find(name).unwrap_or_else(|error| {
                failure.set(Some(error));
                None
            })
        });
        match failure.take() {
            Some(error) => Err(error),
            None => Ok(formula),
        }
    }

    /// Writes a formula, as far as this person can see it.
    pub fn display(&self, formula: &Formula) -> Result<Displayed> {
        let mut names = HashMap::new();
        for id in formula.mentions() {
            let name = self.get(id)?.and_then(|entry| entry.object.full_name());
            names.insert(id, name);
        }
        Ok(Displayed {
            text: formula.display(|id| names[&id].clone()),
            is_complete: names.values().all(Option::is_some),
        })
    }

    /// `None` if the formula is malformed.
    pub fn search(&self, formula: &Formula) -> Result<Option<Answer>> {
        engine::search(self.db, self.today, &self.person, formula)
    }
}

/// The text of a formula, for someone.
pub struct Displayed {
    /// What they can't see is replaced by "(unknown)".
    pub text: String,
    /// Can they see everything that it mentions?
    pub is_complete: bool,
}
