//! What the graph needs from the database: everything at the start, then only what
//! changes.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ops::Deref,
};

use rusqlite::{Connection, Result};

use super::{
    logins,
    objects::{self, Saved},
};
use crate::model::{Id, Person};

/// Remembers which rows were changed, for the graph to follow. All that changes
/// something is in `store`, and must tell it here: see `changed`.
pub struct Transaction<'a> {
    inner: rusqlite::Transaction<'a>,
    changed: RefCell<Changed>,
}

/// Where something was changed.
#[derive(Default)]
pub(super) struct Changed {
    pub objects: BTreeSet<Id>,
    /// Each tag, with what was tagged or untagged.
    pub taggings: BTreeSet<(Id, Id)>,
    /// Those whose groups were changed.
    pub users: BTreeSet<String>,
}

/// The current state of some rows.
#[derive(Default)]
pub struct Rows {
    /// `None` if it was deleted for good.
    pub objects: Vec<(Id, Option<Saved>)>,
    /// Each tag, with something, and whether it's tagged with it. Either can be in the
    /// trash.
    pub taggings: Vec<(Id, Id, bool)>,
    /// All the groups of each user, whose name is without `~`.
    pub groups: BTreeMap<String, Vec<Person>>,
}

impl Transaction<'_> {
    pub(super) fn changed(&self, f: impl FnOnce(&mut Changed)) {
        f(&mut self.changed.borrow_mut());
    }

    /// The new state of what was changed.
    pub fn changes(&self) -> Result<Rows> {
        let changed = self.changed.borrow();
        let objects = changed
            .objects
            .iter()
            .map(|id| Ok((*id, objects::saved(self, *id)?)));
        let taggings = (changed.taggings.iter())
            .map(|&(tag, target)| Ok((tag, target, objects::is_tagged(self, tag, target)?)));
        let groups =
            (changed.users.iter()).map(|user| Ok((user.clone(), logins::groups_of(self, user)?)));
        Ok(Rows {
            objects: objects.collect::<Result<_>>()?,
            taggings: taggings.collect::<Result<_>>()?,
            groups: groups.collect::<Result<_>>()?,
        })
    }

    pub fn commit(self) -> Result<()> {
        self.inner.commit()
    }
}

impl<'a> From<rusqlite::Transaction<'a>> for Transaction<'a> {
    fn from(inner: rusqlite::Transaction<'a>) -> Self {
        Self {
            inner,
            changed: RefCell::default(),
        }
    }
}

/// To read.
impl Deref for Transaction<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.inner
    }
}

/// All that is in the database.
pub fn everything(db: &Connection) -> Result<Rows> {
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (user, group) in logins::groups(db)? {
        groups.entry(user).or_default().push(group);
    }
    let taggings = objects::taggings(db)?.into_iter();
    let objects = objects::all_saved(db)?.into_iter();
    Ok(Rows {
        objects: objects.map(|saved| (saved.entry.id, Some(saved))).collect(),
        taggings: taggings.map(|(tag, target)| (tag, target, true)).collect(),
        groups,
    })
}
