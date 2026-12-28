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

/// What an object is, without its contents. For `kind:` in formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bookmark,
    Tag,
    Query,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Bookmark => "bookmark",
            Self::Tag => "tag",
            Self::Query => "query",
        })
    }
}

/// The text can't be read as a [`Kind`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid kind {0:?}: expected bookmark, tag or query")]
pub struct InvalidKind(String);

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
#[derive(Clone, Debug)]
pub struct Object {
    pub title: String,
    /// Any text, with several lines.
    pub description: String,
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
#[derive(Clone, Debug)]
pub enum Content {
    Bookmark {
        url: Url,
    },
    /// Contains what is tagged with it. This can be any object, including another
    /// tag, which is how the hierarchy is made.
    Tag {
        key: Key,
    },
    /// Contains the results of its formula, computed by the engine.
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

    pub fn kind(&self) -> Kind {
        match self.content {
            Content::Bookmark { .. } => Kind::Bookmark,
            Content::Tag { .. } => Kind::Tag,
            Content::Query { .. } => Kind::Query,
        }
    }

    /// `None` for bookmarks, which have no name.
    pub fn key(&self) -> Option<&Key> {
        match &self.content {
            Content::Bookmark { .. } => None,
            Content::Tag { key } | Content::Query { key, .. } => Some(key),
        }
    }

    /// How to mention it in a formula, like `~lucas/movies`. `None` for bookmarks.
    pub fn full_name(&self) -> Option<String> {
        self.key().map(|key| format!("{}/{key}", self.owner))
    }
}
