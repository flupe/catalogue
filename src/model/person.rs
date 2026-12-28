//! Users and groups.

use std::{fmt, str::FromStr};

/// Who can own or read something. Written `~lucas` for a user and `@cinema` for a
/// group. The special groups `users` and `public` have no prefix.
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
#[error("invalid person {0:?}; examples: ~lucas, @cinema, users, public")]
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
        let lower = s.to_lowercase();
        let (person, name): (fn(String) -> Self, _) = match lower.as_str() {
            "users" => return Ok(Self::SignedUsers),
            "public" => return Ok(Self::Public),
            other => match (other.strip_prefix('~'), other.strip_prefix('@')) {
                (Some(name), _) => (Self::User, name),
                (_, Some(name)) => (Self::Group, name),
                _ => return Err(invalid()),
            },
        };
        // These characters would be ambiguous in a formula.
        if name.is_empty() || name.contains(|c: char| c.is_whitespace() || "/:()\"".contains(c)) {
            return Err(invalid());
        }
        Ok(person(name.to_owned()))
    }
}

impl fmt::Display for Person {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::User(name) => write!(f, "~{name}"),
            Self::Group(name) => write!(f, "@{name}"),
            Self::SignedUsers => write!(f, "users"),
            Self::Public => write!(f, "public"),
        }
    }
}
