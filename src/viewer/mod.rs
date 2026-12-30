//! What someone can see of the catalogue.
//!
//! Pages must read everything through [`Viewer`], which leaves out what the person
//! can't read. Nothing they can't see should appear, not even in a count.

mod inclusions;

use std::{cmp::Reverse, collections::BTreeSet};

use jiff::civil::Date;
use rusqlite::Result;
use url::Url;

use crate::{
    engine::{Answer, Graph, View},
    formula::{Formula, SyntaxError},
    model::{Content, Id, Key, Kind, Name, Object, Person},
    store::{self, Entry, Transaction},
};

pub use inclusions::{Inclusions, Inherited};

/// Someone looking at the catalogue. All that they see in one page comes from the
/// same state of it, so it's consistent.
pub struct Viewer<'a> {
    /// For what isn't in memory. In the same state as `view`, until something is
    /// changed.
    pub(crate) db: &'a Transaction<'a>,
    pub(crate) view: View<'a>,
    pub person: Person,
    pub today: Date,
}

impl<'a> Viewer<'a> {
    pub fn new(db: &'a Transaction, graph: &'a Graph, person: Person) -> Self {
        Self {
            db,
            view: View::new(graph, &person),
            person,
            today: graph.today,
        }
    }

    /// Everyone that this person counts as. See [`Graph::identities`].
    pub fn identities(&self) -> &[Person] {
        &self.view.identities
    }

    /// Does this person belong to the owner? This is needed to change an object, and
    /// to add a tag to something. In any case, visitors can't change anything.
    pub fn can_change(&self, object: &Object) -> bool {
        self.person.is_user() && self.identities().contains(&object.owner)
    }

    pub fn get(&self, id: Id) -> Option<&'a Entry> {
        self.view.get(id)
    }

    /// The description of an object that this person can read.
    pub fn description(&self, entry: &Entry) -> Result<String> {
        store::description(self.db, entry.id)
    }

    /// Part of these objects, once sorted: tags, then queries, then bookmarks from
    /// the most recent.
    pub fn sorted(&self, ids: &[Id], offset: usize, limit: usize) -> Vec<&'a Entry> {
        let entries = ids.iter().filter_map(|id| self.get(*id));
        let (mut bookmarks, mut entries): (Vec<_>, Vec<_>) =
            entries.partition(|entry| entry.object.kind() == Kind::Bookmark);
        entries.sort_by_cached_key(|entry| (entry.object.kind() == Kind::Query, by_title(entry)));
        bookmarks.sort_by_key(|entry| latest_first(entry));
        entries.extend(bookmarks);
        entries.into_iter().skip(offset).take(limit).collect()
    }

    pub fn latest_bookmarks(&self, limit: usize) -> Vec<&'a Entry> {
        self.view.latest_bookmarks().take(limit).collect()
    }

    /// The tags of an object.
    pub fn tags_of(&self, id: Id) -> Vec<&'a Entry> {
        let mut tags: Vec<_> = self.view.tags_of(id).collect();
        tags.sort_by_cached_key(|tag| by_title(tag));
        tags
    }

    /// The bookmarks with this address.
    pub fn at_address(&self, url: &Url) -> Vec<&'a Entry> {
        self.view.at_address(url).collect()
    }

    /// How many bookmarks have the same address as this one, itself included. Other
    /// objects have none.
    pub fn versions(&self, entry: &Entry) -> usize {
        match &entry.object.content {
            Content::Bookmark { url } => self.view.at_address(url).count(),
            _ => 0,
        }
    }

    /// Sorted by name.
    pub fn tags_and_queries(&self) -> Vec<&'a Entry> {
        let mut named: Vec<_> = self.view.all_named().collect();
        named.sort_by_key(|entry| (entry.object.key(), entry.id));
        named
    }

    /// The people that appear on objects. Some may not be able to log in any more.
    pub fn people(&self) -> BTreeSet<String> {
        self.view
            .people()
            .map(|person| person.to_string())
            .collect()
    }

    /// What a tag directly contains, or the results of a query.
    pub fn inside(&self, id: Id) -> impl Iterator<Item = &'a Entry> {
        self.view.inside(id)
    }

    /// Can someone go from each of these objects to the next one, by following links?
    pub fn is_path(&self, steps: &[Id]) -> bool {
        self.view.is_path(steps)
    }

    /// The tags and queries directly inside another: tags first, then by title.
    pub fn folders_in(&self, id: Id) -> Vec<&'a Entry> {
        let mut folders: Vec<_> = self.view.folders_in(id).collect();
        folders.sort_by_cached_key(|entry| (entry.object.kind() == Kind::Query, by_title(entry)));
        folders
    }

    /// The homes, where browsing starts: one's own, those of one's groups, then those
    /// of others.
    pub fn homes(&self) -> Vec<&'a Entry> {
        let mut homes: Vec<_> = (self.view.all_named())
            .filter(|entry| entry.object.is_home())
            .collect();
        homes.sort_by_cached_key(|home| {
            let mut identities = self.identities().iter();
            let position = identities.position(|person| *person == home.object.owner);
            (position.unwrap_or(usize::MAX), by_title(home))
        });
        homes
    }

    /// The tag that this person has chosen for the sidebar, as long as they can see it.
    pub fn sidebar_tag(&self) -> Result<Option<&'a Entry>> {
        let Person::User(name) = &self.person else {
            return Ok(None);
        };
        Ok(store::sidebar(self.db, name)?.and_then(|id| self.get(id)))
    }

    /// This person's own home. Visitors have none.
    pub fn own_home(&self) -> Option<Id> {
        (self.person.is_user()).then(|| self.home_of(&self.person))?
    }

    /// The home of a user or group, if this person can see it.
    pub fn home_of(&self, owner: &Person) -> Option<Id> {
        self.view.named(owner, &Key::home()).map(|home| home.id)
    }

    /// The tag or query with this name. A short name means one's own, or else a
    /// public one.
    pub fn find(&self, name: &Name) -> Option<Id> {
        let owned_by = |owner| self.view.named(owner, &name.key);
        let found = match &name.owner {
            Some(owner) => owned_by(owner),
            None => owned_by(&self.person).or_else(|| owned_by(&Person::Public)),
        };
        found.map(|entry| entry.id)
    }

    /// The shortest name that finds this tag or query, for this person.
    pub fn shortest_name(&self, entry: &Entry) -> Option<String> {
        let key = entry.object.key()?;
        let short = Name {
            owner: None,
            key: key.clone(),
        };
        if self.find(&short) == Some(entry.id) {
            Some(key.to_string())
        } else {
            entry.object.full_name()
        }
    }

    /// Reads a formula typed by this person.
    pub fn parse(&self, text: &str) -> std::result::Result<Formula, SyntaxError> {
        Formula::parse(text, &self.person, |name| self.find(name))
    }

    /// Writes a formula, as far as this person can see it.
    pub fn display(&self, formula: &Formula) -> Displayed {
        let name = |id| self.get(id).and_then(|entry| entry.object.full_name());
        Displayed {
            text: formula.display(name),
            is_complete: formula.mentions().iter().all(|id| self.get(*id).is_some()),
        }
    }

    /// `None` if the formula is malformed.
    pub fn search(&self, formula: &Formula) -> Option<Answer> {
        self.view.search(formula)
    }
}

/// To sort objects by title.
fn by_title(entry: &Entry) -> (String, Id) {
    (entry.object.title.to_lowercase(), entry.id)
}

/// To sort bookmarks.
fn latest_first(entry: &Entry) -> Reverse<(Date, Id)> {
    Reverse((entry.object.created, entry.id))
}

/// The text of a formula, for someone.
pub struct Displayed {
    /// What they can't see is replaced by "(unknown)".
    pub text: String,
    /// Can they see everything that it mentions?
    pub is_complete: bool,
}
