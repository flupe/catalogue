//! What a catalogue is made of: objects, persons and names.
//!
//! These are plain values, without any access to the database.

mod name;
mod person;

use std::{fmt, str::FromStr};

use jiff::civil::Date;
use url::Url;

use crate::formula::Formula;
pub use name::{InvalidKey, InvalidName, Key, Name};
pub use person::{InvalidPerson, Person};

/// Identifies an object. Never changes, unlike its name or owner, so this is what
/// taggings and formulas refer to.
pub type Id = i64;

/// What an object is. For `kind:` in formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Bookmark,
    Tag,
    Query,
}

// TODO: derive this directly
impl fmt::Display for Kind {
    #[rustfmt::skip] // aligned
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Bookmark => "bookmark",
            Self::Tag      => "tag",
            Self::Query    => "query",
        })
    }
}

/// The text can't be read as a [`Kind`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid kind {0:?}: expected bookmark, tag or query")]
pub struct InvalidKind(String);

// TODO: derive this directly
impl FromStr for Kind {
    type Err = InvalidKind;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "bookmark" => Ok(Self::Bookmark),
            "tag" => Ok(Self::Tag),
            "query" => Ok(Self::Query),
            _ => Err(InvalidKind(s.to_owned())),
        }
    }
}

/// A bookmark, tag or query. They have much in common: all can be owned, shared,
/// tagged and found by queries. What differs is in [`Content`].
///
/// The description isn't there, because it can be long, and only the page of the object
/// needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub title: String,
    /// Who can change it. The owner of a tag can also add it to objects.
    pub owner: Person,
    /// Who can read it, in addition to the owner.
    pub readers: Vec<Person>,
    /// Name of the user who created it. Gives no permission.
    pub creator: String,
    pub created: Date,
    pub content: Content,
}

/// What is specific to each kind of object.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Bookmark {
        url: Url,
    },
    Tag {
        key: Key,
    },
    Query {
        key: Key,
        formula: Formula,
        /// Do its results also belong to its tags?
        open: bool,
    },
}

impl Object {
    /// Is it where the things of its owner start? See [`Key::home`].
    pub fn is_home(&self) -> bool {
        matches!(&self.content, Content::Tag { key } if *key == Key::home())
    }

    #[rustfmt::skip] // aligned
    pub fn kind(&self) -> Kind {
        match self.content {
            Content::Bookmark { .. } => Kind::Bookmark,
            Content::Tag      { .. } => Kind::Tag,
            Content::Query    { .. } => Kind::Query,
        }
    }

    /// `None` for bookmarks, which have no name.
    pub fn key(&self) -> Option<&Key> {
        match &self.content {
            Content::Bookmark { .. } => None,
            Content::Tag { key } | Content::Query { key, .. } => Some(key),
        }
    }

    /// Only queries have one.
    pub fn formula(&self) -> Option<&Formula> {
        match &self.content {
            Content::Query { formula, .. } => Some(formula),
            _ => None,
        }
    }

    /// Can someone read it, if they count as all of these `identities`?
    pub fn is_readable(&self, identities: &[Person]) -> bool {
        let mut allowed = self.readers.iter().chain([&self.owner]);
        allowed.any(|person| identities.contains(person))
    }

    /// How to mention it in a formula, like `~lucas/movies`. `None` for bookmarks.
    pub fn full_name(&self) -> Option<String> {
        self.key().map(|key| format!("{}/{key}", self.owner))
    }
}
