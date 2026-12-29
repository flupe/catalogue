//! What someone can change in the catalogue.
//!
//! All changes must go through [`Editor`], which checks that they are allowed. The
//! caller must cancel the transaction if there is an error, because part of the
//! change could already be done.

#[cfg(test)]
mod tests;

use std::{cell::RefCell, collections::HashMap};

use rusqlite::ErrorCode;

use crate::{
    error::{Error, Result},
    model::{Content, Id, Key, Kind, Object, Person},
    store::{self, Entry},
    viewer::Viewer,
};

/// Someone who is logged in, and can make changes.
pub struct Editor<'a> {
    pub viewer: &'a Viewer<'a>,
    /// Without `~`.
    pub name: &'a str,
    /// What was added since the start, which the viewer can't see. The rest of what an
    /// editor changes isn't needed again.
    added: RefCell<HashMap<Id, Object>>,
}

impl<'a> Editor<'a> {
    /// This person must be logged in. For others, what needs an editor doesn't exist.
    pub fn new(viewer: &'a Viewer) -> Result<Self> {
        match &viewer.person {
            Person::User(name) => Ok(Self {
                viewer,
                name,
                added: RefCell::default(),
            }),
            _ => Err(Error::NotFound),
        }
    }

    /// An object that this person can change.
    pub fn owned(&self, id: Id) -> Result<&'a Entry> {
        let entry = self.viewer.get(id);
        entry
            .filter(|entry| self.viewer.can_change(&entry.object))
            .ok_or(Error::NotFound)
    }

    /// Chooses the tag that the sidebar shows to this person. Without one, it shows the
    /// homes.
    pub fn set_sidebar(&self, tag: Option<Id>) -> Result<()> {
        if let Some(id) = tag {
            let entry = self.viewer.get(id).ok_or(Error::NotFound)?;
            if entry.object.kind() != Kind::Tag {
                return Err(Error::Invalid("the sidebar can only show a tag".to_owned()));
            }
        }
        Ok(store::set_sidebar(self.viewer.db, self.name, tag)?)
    }

    /// Something that this person can see, even if this editor has just added it.
    pub fn get(&self, id: Id) -> Result<Object> {
        let added = self.added.borrow().get(&id).cloned();
        let entry = || self.viewer.get(id).map(|entry| entry.object.clone());
        added.or_else(entry).ok_or(Error::NotFound)
    }

    /// The same, for a tag or query with this owner and name.
    pub fn named(&self, owner: &Person, key: &Key) -> Option<Id> {
        let added = self.added.borrow();
        let mut added = added.iter().filter(|(_, object)| object.owner == *owner);
        let added = added.find(|(_, object)| object.key() == Some(key));
        let entry = || self.viewer.view.named(owner, key).map(|entry| entry.id);
        added.map(|(id, _)| *id).or_else(entry)
    }

    /// A new tag to put on `object`. Those who can see the object can also see the
    /// tag.
    pub fn tag_for(&self, object: &Object, owner: Person, key: Key) -> Object {
        let mut readers = object.readers.clone();
        readers.push(object.owner.clone());
        readers.retain(|person| *person != owner);
        Object {
            title: key.to_string(),
            owner,
            readers,
            creator: self.name.to_owned(),
            created: self.viewer.today,
            content: Content::Tag { key },
        }
    }

    /// Creates the homes of this person and of their groups, if they don't exist. Only
    /// their owners can see them, until they decide otherwise.
    pub fn add_homes(&self) -> Result<()> {
        for owner in self.viewer.identities() {
            if self.viewer.home_of(owner).is_none() {
                let home = Object {
                    title: owner.to_string(),
                    owner: owner.clone(),
                    readers: vec![],
                    creator: self.name.to_owned(),
                    created: self.viewer.today,
                    content: Content::Tag { key: Key::home() },
                };
                self.add(&home, "")?;
            }
        }
        Ok(())
    }

    pub fn add(&self, object: &Object, description: &str) -> Result<Id> {
        self.check(object)?;
        self.check_mentions(None, object)?;
        let id =
            store::add(self.viewer.db, object, description).map_err(|e| name_taken(e, object))?;
        self.added.borrow_mut().insert(id, object.clone());
        Ok(id)
    }

    /// Replaces everything in an object, except its kind, creator and date. `version`
    /// is the one that was edited: if there is another one since, nothing is changed.
    pub fn replace(&self, id: Id, version: i64, new: &Object, description: &str) -> Result<()> {
        let current = self.owned(id)?;
        if version != current.version {
            return Err(Error::Invalid("someone else has just changed this".into()));
        }
        let old = &current.object;
        if old.is_home() && !(new.is_home() && new.owner == old.owner) {
            return Err(Error::Invalid(
                "a home can't change its name or owner".into(),
            ));
        }
        self.check(new)?;
        // A query can already be broken, and must stay possible to rename.
        if old.formula() != new.formula() || old.owner != new.owner {
            self.check_mentions(Some(id), new)?;
        }
        store::replace(self.viewer.db, id, new, description).map_err(|e| name_taken(e, new))?;
        Ok(())
    }

    fn check(&self, object: &Object) -> Result<()> {
        let title = &object.title;
        if title.trim().is_empty() || title.contains(char::is_control) {
            return Err(Error::Invalid("the title must be one line of text".into()));
        }
        if let Content::Bookmark { url } = &object.content
            && !is_web(url.as_str())
        {
            return Err(Error::Invalid(
                "the address must start with http:// or https://".into(),
            ));
        }
        if object.kind() == Kind::Query && object.key() == Some(&Key::home()) {
            return Err(Error::Invalid(
                "the name \"home\" is reserved for a tag".into(),
            ));
        }
        if !self.viewer.can_change(object) {
            return Err(Error::Invalid(format!(
                "you can't make {} the owner, because you don't belong to it",
                object.owner
            )));
        }
        Ok(())
    }

    /// A query runs with the rights of its owner, so they must be able to read what
    /// it mentions. It can mention itself, once it has an `id`.
    fn check_mentions(&self, id: Option<Id>, object: &Object) -> Result<()> {
        let Some(formula) = object.formula() else {
            return Ok(());
        };
        let identities = self.viewer.view.graph.identities(&object.owner);
        for mention in formula.mentions() {
            // Whoever changes a query belongs to its owner, so can see at least as much.
            let mentioned = self.get(mention).ok();
            let is_readable = mentioned
                .as_ref()
                .is_some_and(|it| it.is_readable(&identities));
            if Some(mention) != id && !is_readable {
                let name = mentioned.and_then(|it| it.full_name());
                return Err(Error::Invalid(format!(
                    "the query would run with the rights of its owner, {}, who can't see {}",
                    object.owner,
                    name.unwrap_or("something that it mentions".into())
                )));
            }
        }
        Ok(())
    }

    /// Can this person put things in this tag, and remove them?
    fn check_usable(&self, id: Id) -> Result<()> {
        let tag = self.get(id)?;
        let name = tag.full_name().unwrap_or_default();
        if tag.kind() != Kind::Tag {
            return Err(Error::Invalid(format!(
                "{name} is a query, and only tags can contain things"
            )));
        }
        if !self.viewer.can_change(&tag) {
            return Err(Error::Invalid(format!(
                "only the owner of {name} can put things in it"
            )));
        }
        Ok(())
    }

    pub fn tag(&self, tag: Id, target: Id) -> Result<()> {
        self.check_usable(tag)?;
        self.get(target)?;
        store::add_tagging(self.viewer.db, tag, target, self.name, self.viewer.today)?;
        Ok(())
    }

    pub fn untag(&self, tag: Id, target: Id) -> Result<()> {
        self.check_usable(tag)?;
        self.get(target)?;
        store::remove_tagging(self.viewer.db, tag, target)?;
        Ok(())
    }

    /// Moves something to the trash, where it no longer exists for anyone. Its
    /// taggings are kept, and come back with it.
    pub fn delete(&self, id: Id) -> Result<()> {
        if self.owned(id)?.object.is_home() {
            return Err(Error::Invalid("a home can't be deleted".into()));
        }
        store::set_trashed(self.viewer.db, id, true)?;
        Ok(())
    }

    /// What this person can restore, starting with the last deleted.
    pub fn trash(&self) -> impl Iterator<Item = &'a Entry> {
        self.viewer.view.trash()
    }

    pub fn restore(&self, id: Id) -> Result<()> {
        let entry = self.trash().find(|entry| entry.id == id);
        let object = &entry.ok_or(Error::NotFound)?.object;
        store::set_trashed(self.viewer.db, id, false).map_err(|e| name_taken(e, object))
    }

    /// Deletes for good those that this person could restore. The others are ignored:
    /// someone may have just restored or deleted them.
    pub fn empty_trash(&self, ids: &[Id]) -> Result<()> {
        for entry in self.trash().filter(|entry| ids.contains(&entry.id)) {
            store::delete(self.viewer.db, entry.id)?;
        }
        Ok(())
    }
}

/// Other addresses, like `javascript:`, could run code in the browser of whoever
/// follows them.
pub fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// The only constraint of the tables that a person can break is that names are
/// unique.
fn name_taken(error: rusqlite::Error, object: &Object) -> Error {
    match (error.sqlite_error_code(), object.full_name()) {
        (Some(ErrorCode::ConstraintViolation), Some(name)) => {
            Error::Invalid(format!("there is already something named {name}"))
        }
        _ => Error::Database(error),
    }
}
