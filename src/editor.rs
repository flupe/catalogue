//! What someone can change in the catalogue.
//!
//! All changes must go through [`Editor`], which checks that they are allowed. The
//! caller must cancel the transaction if there is an error, because part of the
//! change could already be done.

#[cfg(test)]
mod tests;

use rusqlite::{ErrorCode, params_from_iter};
use url::Url;

use crate::{
    error::{Error, Result},
    model::{Content, Id, Key, Kind, Name, Object, Person},
    store::{self, Entry},
    viewer::Viewer,
};

/// Someone who is logged in, and can make changes.
pub struct Editor<'a> {
    pub viewer: &'a Viewer<'a>,
    /// Without `~`.
    pub name: &'a str,
}

impl<'a> Editor<'a> {
    /// This person must be logged in. For others, what needs an editor doesn't exist.
    pub fn new(viewer: &'a Viewer) -> Result<Self> {
        match &viewer.person {
            Person::User(name) => Ok(Self { viewer, name }),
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

    // The three below also find what this editor has just changed, unlike the viewer.

    pub fn saved(&self, id: Id) -> Result<Entry> {
        let entry = store::get(self.viewer.db, self.viewer.identities(), id)?;
        entry.ok_or(Error::NotFound)
    }

    pub fn saved_name(&self, name: &Name) -> Result<Option<Id>> {
        Ok(store::find(self.viewer.db, &self.viewer.person, name)?)
    }

    /// One of the bookmarks with this address.
    pub fn saved_address(&self, url: &Url) -> Result<Option<Id>> {
        let identities = self.viewer.identities();
        Ok(store::find_address(self.viewer.db, identities, url)?)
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
            let name = Name {
                owner: Some(owner.clone()),
                key: Key::home(),
            };
            if self.viewer.find(&name).is_none() {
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
        let id =
            store::add(self.viewer.db, object, description).map_err(|e| name_taken(e, object))?;
        self.check_mentions(object)?;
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
        store::replace(self.viewer.db, id, new, description).map_err(|e| name_taken(e, new))?;
        // A query can already be broken, and must stay possible to rename.
        if old.formula() != new.formula() || old.owner != new.owner {
            self.check_mentions(new)?;
        }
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
    /// it mentions. This is checked once the query is saved, since it can mention
    /// itself.
    fn check_mentions(&self, object: &Object) -> Result<()> {
        let Some(formula) = object.formula() else {
            return Ok(());
        };
        let identities = store::identities(self.viewer.db, &object.owner)?;
        for id in formula.mentions() {
            if !store::can_read(self.viewer.db, &identities, id)? {
                let name = self.viewer.get(id).and_then(|e| e.object.full_name());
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
        let tag = self.saved(id)?;
        let name = tag.object.full_name().unwrap_or_default();
        if tag.object.kind() != Kind::Tag {
            return Err(Error::Invalid(format!(
                "{name} is a query, and only tags can contain things"
            )));
        }
        if !self.viewer.can_change(&tag.object) {
            return Err(Error::Invalid(format!(
                "only the owner of {name} can put things in it"
            )));
        }
        Ok(())
    }

    pub fn tag(&self, tag: Id, target: Id) -> Result<()> {
        self.check_usable(tag)?;
        self.saved(target)?;
        store::add_tagging(self.viewer.db, tag, target, self.name, self.viewer.today)?;
        Ok(())
    }

    pub fn untag(&self, tag: Id, target: Id) -> Result<()> {
        self.check_usable(tag)?;
        self.saved(target)?;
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
    pub fn trash(&self) -> Result<Vec<Entry>> {
        let identities = self.viewer.identities();
        let owners = vec!["?"; identities.len()].join(", ");
        let condition =
            format!("trashed IS NOT NULL AND owner IN ({owners}) ORDER BY trashed DESC, id DESC");
        let params = params_from_iter(identities);
        Ok(store::select(self.viewer.db, &condition, params)?)
    }

    pub fn restore(&self, id: Id) -> Result<()> {
        let trash = self.trash()?;
        let entry = trash.iter().find(|entry| entry.id == id);
        let object = &entry.ok_or(Error::NotFound)?.object;
        store::set_trashed(self.viewer.db, id, false).map_err(|e| name_taken(e, object))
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
