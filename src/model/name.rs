//! The names of tags and queries.

use std::{fmt, str::FromStr};

use super::person::{InvalidPerson, Person};

/// The short name of a tag or query, like `movies`. Two objects of the same owner
/// can't have the same one.
///
/// Can only be made by parsing, so it's always valid and in lower case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(String);

/// The text can't be read as a [`Key`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid name {0:?}: only letters, digits, and - _ . # are possible")]
pub struct InvalidKey(String);

impl Key {
    /// The name of the tag where the things of each person or group start.
    /// The site creates it, and shows what it contains on the home page.
    pub fn home() -> Self {
        Self("home".to_owned())
    }
}

impl FromStr for Key {
    type Err = InvalidKey;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let allowed = |c: char| c.is_alphanumeric() || "-_.#".contains(c);
        if !s.is_empty() && s.chars().all(allowed) {
            Ok(Self(s.to_lowercase()))
        } else {
            Err(InvalidKey(s.to_owned()))
        }
    }
}

// TODO: derive this
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How someone mentions a tag or query: `~lucas/movies`, or only `movies`.
/// [`Viewer::find`](crate::viewer::Viewer::find) gives the object it means.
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
        // Neither owners nor keys can contain "/".
        let (owner, key) = match s.split_once('/') {
            Some((owner, key)) => (Some(owner.parse()?), key),
            None => (None, s),
        };
        Ok(Self {
            owner,
            key: key.parse()?,
        })
    }
}
