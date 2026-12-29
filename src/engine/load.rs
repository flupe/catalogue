//! Keeps the graph in the same state as the database.

use std::{
    collections::{BTreeSet, HashMap},
    hash::Hash,
};

use jiff::civil::Date;
use rusqlite::{Connection, Result};

use super::{Graph, Set, results::run_queries};
use crate::{
    formula::Property,
    model::{Content, Id, Object},
    store::{self, Entry, Rows},
};

impl Graph {
    /// Reads everything. This must not happen during a change.
    pub fn load(db: &Connection, today: Date) -> Result<Self> {
        let mut graph = Self::empty(today);
        graph.update(store::everything(db)?);
        Ok(graph)
    }

    /// Replaces what has changed, and runs the saved queries again. The result is the
    /// same as if everything was read again.
    pub fn update(&mut self, rows: Rows) {
        let Rows {
            objects,
            taggings,
            groups,
        } = rows;
        for (user, groups) in groups {
            if groups.is_empty() {
                self.groups.remove(&user);
            } else {
                self.groups.insert(user, groups);
            }
        }
        for (tag, target, is_tagged) in taggings {
            put(&mut self.tagged, tag, target, is_tagged);
        }
        // First remove all the old ones, because one can take the name of another.
        for (id, _) in &objects {
            self.trash.remove(id);
            if let Some(old) = self.objects.remove(id) {
                self.index(&old, false);
            }
        }
        for (id, saved) in objects {
            let Some(saved) = saved else {
                continue; // deleted for good
            };
            if saved.trashed.is_some() {
                self.trash.insert(id, saved);
            } else {
                self.index(&saved.entry, true);
                self.objects.insert(id, saved.entry);
            }
        }
        (self.certain, self.possible) = run_queries(self);
    }

    /// Adds an object to all the indexes, or removes it from them.
    fn index(&mut self, entry: &Entry, add: bool) {
        let Entry { id, object, .. } = entry;
        for property in indexed(object) {
            put(&mut self.having, property, *id, add);
        }
        put_in(&mut self.dates, (object.created, *id), add);
        if let Content::Bookmark { url } = &object.content {
            put_in(&mut self.addresses, (url.clone(), *id), add);
            let host = url.host_str().unwrap_or_default();
            put(&mut self.hosts, host.to_owned(), *id, add);
        }
        if let Some(key) = object.key() {
            let names = self.named.entry(object.owner.clone()).or_default();
            if add {
                names.insert(key.clone(), *id);
            } else {
                names.remove(key);
                if names.is_empty() {
                    self.named.remove(&object.owner);
                }
            }
        }
        let is_opened = match object.content {
            Content::Bookmark { .. } => false,
            Content::Tag { .. } => true,
            Content::Query { open, .. } => open,
        };
        if add && is_opened {
            self.opened.insert(*id as u64);
        } else {
            self.opened.remove(*id as u64);
        }
    }
}

/// The properties for which [`Graph`] knows all the objects.
fn indexed(object: &Object) -> impl Iterator<Item = Property> {
    let can_read = object.readers.iter().chain([&object.owner]);
    can_read.cloned().map(Property::ReadableBy).chain([
        Property::Kind(object.kind()),
        Property::OwnedBy(object.owner.clone()),
        Property::CreatedBy(object.creator.clone()),
    ])
}

/// Adds an object to the set with this key, or removes it. There are no empty sets.
fn put<K: Eq + Hash>(sets: &mut HashMap<K, Set>, key: K, id: Id, add: bool) {
    let id = id as u64;
    if add {
        sets.entry(key).or_default().insert(id);
    } else if let Some(set) = sets.get_mut(&key) {
        set.remove(id);
        if set.is_empty() {
            sets.remove(&key);
        }
    }
}

fn put_in<T: Ord>(set: &mut BTreeSet<T>, item: T, add: bool) {
    if add {
        set.insert(item);
    } else {
        set.remove(&item);
    }
}
