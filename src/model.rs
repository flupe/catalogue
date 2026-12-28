//! What a catalogue is made of: objects, persons and names.
//!
//! These are plain values, without any access to the database.

use std::{fmt, str::FromStr};

use jiff::civil::Date;
use url::Url;

use crate::formula::Formula;

/// Identifies an object. Never changes, unlike its name or owner, so this is what
/// taggings and formulas refer to.
pub type Id = i64;

/// Who can own or read something. Written `u:lucas` for a user and `g:cinema` for a
/// group, where `g:signed-users` and `g:public` are special.
///
/// Names are in lower case.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Person {
    User(String),
    /// A group managed by the auth system.
    Group(String),
    /// Everyone who has an account.
    SignedUsers,
    /// Everyone, including anonymous visitors.
    Public,
}

/// The text can't be read as a [`Person`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid person {0:?}; examples: u:lucas, g:cinema, g:public")]
pub struct InvalidPerson(String);

impl FromStr for Person {
    type Err = InvalidPerson;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidPerson(s.to_owned());
        let (kind, name) = s.split_once(':').ok_or_else(invalid)?;
        let name = name.to_lowercase();
        // These characters would be ambiguous in a formula.
        if name.is_empty() || name.contains(|c: char| c.is_whitespace() || "/:()\"".contains(c)) {
            return Err(invalid());
        }
        match (kind, name.as_str()) {
            ("u" | "U", _) => Ok(Self::User(name)),
            ("g" | "G", "public") => Ok(Self::Public),
            ("g" | "G", "signed-users") => Ok(Self::SignedUsers),
            ("g" | "G", _) => Ok(Self::Group(name)),
            _ => Err(invalid()),
        }
    }
}

impl fmt::Display for Person {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::User(name) => write!(f, "u:{name}"),
            Self::Group(name) => write!(f, "g:{name}"),
            Self::SignedUsers => write!(f, "g:signed-users"),
            Self::Public => write!(f, "g:public"),
        }
    }
}

/// The short name of a tag or query, like `movies`. Two objects of the same owner
/// can't have the same one.
///
/// Can only be made by parsing, so it's always valid and in lower case.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key(String);

/// The text can't be read as a [`Key`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid name {0:?}: only letters, digits, and - _ . / # are possible")]
pub struct InvalidKey(String);

impl FromStr for Key {
    type Err = InvalidKey;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let allowed = |c: char| c.is_alphanumeric() || "-_./#".contains(c);
        if !s.is_empty() && s.chars().all(allowed) {
            Ok(Self(s.to_lowercase()))
        } else {
            Err(InvalidKey(s.to_owned()))
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How someone mentions a tag or query: `u:lucas/movies`, or only `movies`.
/// [`store::find`](crate::store::find) gives the object it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    /// `None` for a short name, whose meaning depends on who writes it.
    pub owner: Option<Person>,
    pub key: Key,
}

/// The text can't be read as a [`Name`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidName {
    #[error(transparent)]
    Person(#[from] InvalidPerson),
    #[error(transparent)]
    Key(#[from] InvalidKey),
}

impl FromStr for Name {
    type Err = InvalidName;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // Keys can't contain ":", so there is an owner if and only if it appears.
        let (owner, key) = match s.split_once('/') {
            Some((owner, key)) if owner.contains(':') => (Some(owner.parse()?), key),
            _ => (None, s),
        };
        Ok(Self {
            owner,
            key: key.parse()?,
        })
    }
}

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

    /// How to mention it in a formula, like `u:lucas/movies`. `None` for bookmarks.
    pub fn full_name(&self) -> Option<String> {
        self.key().map(|key| format!("{}/{key}", self.owner))
    }
}
