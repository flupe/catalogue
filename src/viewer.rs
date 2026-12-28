//! What someone can see of the catalogue.
//!
//! Pages must read everything through [`Viewer`], which leaves out what the person
//! can't read. Nothing they can't see should appear, not even in a count.

use std::collections::{HashMap, HashSet};

use jiff::civil::Date;
use rusqlite::{Result, ToSql, Transaction, params_from_iter};

use crate::{
    engine::{self, Answer},
    formula::{Condition, Formula, SyntaxError},
    model::{Id, Person},
    store::{self, Entry},
};

/// Someone looking at the catalogue. All that they see in one page comes from the
/// same transaction, so it's consistent.
pub struct Viewer<'a> {
    db: &'a Transaction<'a>,
    pub person: Person,
    identities: Vec<Person>,
    today: Date,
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

    /// The objects that satisfy a condition in SQL, where each `?` stands for one of
    /// the `params`. An order can follow the condition.
    fn select(&self, condition: &str, params: &[&dyn ToSql]) -> Result<Vec<Entry>> {
        let names: Vec<_> = (1..=self.identities.len())
            .map(|i| format!("?{i}"))
            .collect();
        let condition = format!("{} AND {condition}", store::readable(&names));
        let identities = self.identities.iter().map(|person| person as &dyn ToSql);
        let params = params_from_iter(identities.chain(params.iter().copied()));
        store::select(self.db, &condition, params)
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

    /// The tags of an object.
    pub fn tags_of(&self, id: Id) -> Result<Vec<Entry>> {
        self.select(
            "id IN (SELECT tag FROM tagging WHERE target = ?) ORDER BY title COLLATE NOCASE, id",
            &[&id],
        )
    }

    /// The other bookmarks with the same address.
    pub fn same_address(&self, bookmark: Id, url: &str) -> Result<Vec<Entry>> {
        self.select("url = ? AND id <> ? ORDER BY id", &[&url, &bookmark])
    }

    /// Tags from which all the others can be reached: those that aren't in another
    /// one, and one for each cycle that would be missed otherwise.
    pub fn top_tags(&self) -> Result<Vec<Entry>> {
        let tags = self.select("kind = 'tag' ORDER BY title COLLATE NOCASE, id", &[])?;
        let visible: HashSet<Id> = tags.iter().map(|tag| tag.id).collect();
        let mut contents: HashMap<Id, Vec<Id>> = HashMap::new();
        let mut inside = HashSet::new();
        let mut taggings = self.db.prepare_cached(
            "SELECT tag, target FROM tagging JOIN object ON id = target WHERE kind = 'tag'",
        )?;
        for tagging in taggings.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (tag, target): (Id, Id) = tagging?;
            if visible.contains(&tag) && visible.contains(&target) {
                contents.entry(tag).or_default().push(target);
                inside.insert(target);
            }
        }

        let (mut top, others): (Vec<_>, Vec<_>) =
            tags.into_iter().partition(|tag| !inside.contains(&tag.id));
        let mut reached = HashSet::new();
        let mut reach = |start: Id| {
            let mut to_visit = vec![start];
            while let Some(id) = to_visit.pop() {
                if reached.insert(id) {
                    to_visit.extend(contents.get(&id).into_iter().flatten());
                }
            }
            reached.len()
        };
        let mut count = 0;
        for tag in &top {
            count = reach(tag.id);
        }
        // What remains is only reached through a cycle. Take the first one, then all
        // that it leads to is reached too, and so on.
        for tag in others {
            let before = count;
            count = reach(tag.id);
            if count > before {
                top.push(tag);
            }
        }
        Ok(top)
    }

    /// Reads a formula typed by this person.
    pub fn parse(&self, text: &str) -> Result<std::result::Result<Formula, SyntaxError>> {
        // `Formula::parse` doesn't know about errors of the database.
        let failure = std::cell::Cell::new(None);
        let formula = Formula::parse(text, &self.person, |name| {
            store::find(self.db, &self.person, name).unwrap_or_else(|error| {
                failure.set(Some(error));
                None
            })
        });
        match failure.take() {
            Some(error) => Err(error),
            None => Ok(formula),
        }
    }

    /// The text of a formula, or `None` if it mentions something that this person
    /// can't see.
    pub fn display(&self, formula: &Formula) -> Result<Option<String>> {
        let mut mentioned = HashSet::new();
        formula.for_each(&mut |condition| {
            if let Condition::Under(id) | Condition::Child(id) = condition {
                mentioned.insert(*id);
            }
        });
        let mut names = HashMap::new();
        for id in mentioned {
            match self.get(id)?.and_then(|entry| entry.object.full_name()) {
                Some(name) => names.insert(id, name),
                None => return Ok(None),
            };
        }
        Ok(Some(formula.display(|id| names.get(&id).cloned())))
    }

    pub fn search(&self, formula: &Formula) -> std::result::Result<Answer, engine::Error> {
        engine::search(self.db, self.today, &self.person, formula)
    }
}
