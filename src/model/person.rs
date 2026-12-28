//! Users and groups.

use std::{fmt, str::FromStr};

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

impl Person {
    /// Is it someone in particular, rather than a group?
    pub fn is_user(&self) -> bool {
        matches!(self, Self::User(_))
    }
}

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
