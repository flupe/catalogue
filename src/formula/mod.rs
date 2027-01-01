//! The query language: its structure, and how to read and write it.
//!
//! Reading has two steps. `grammar.rs` finds the structure: what `and`, `or`, `not`
//! and the parentheses apply to. Then `condition.rs` interprets each word, like
//! `under:movies`.

mod condition;
mod grammar;
#[cfg(test)]
mod tests;
mod url_prefix;
mod when;

use std::collections::BTreeSet;

use crate::model::{Id, Name, Person};
pub use condition::{Condition, Property};
pub use url_prefix::UrlPrefix;
pub use when::When;

/// Leaves of type `T`, combined with `and`, `or`, `not` and `under:(...)`.
///
/// The same structure is used with different leaves: the words of the text, then their
/// meaning ([`Condition`]), then what the engine needs to run them. [`Expr::try_map`]
/// goes from one to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr<T> {
    /// A leaf.
    Is(T),
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    /// What satisfies the formula, and what is inside, at any depth. It's the same as
    /// [`Condition::Under`] with a saved query.
    Under(Box<Self>),
}

/// A formula that has been read successfully: a search, or the content of a query.
pub type Formula = Expr<Condition>;

/// Why a formula couldn't be read, and where, to show it to the person typing.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct SyntaxError {
    /// Number of characters before the problem.
    pub position: usize,
    pub message: String,
}

/// Longer formulas are refused.
pub const MAX_LENGTH: usize = 2000;
/// How many parentheses and `not` can be inside each other. Without a limit, a
/// formula could overflow the stack, which stops the whole program.
const MAX_NESTING: usize = 50;

impl<T> Expr<T> {
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }

    pub fn and(self, other: Self) -> Self {
        Self::And(Box::new(self), Box::new(other))
    }

    pub fn or(self, other: Self) -> Self {
        Self::Or(Box::new(self), Box::new(other))
    }

    pub fn under(self) -> Self {
        Self::Under(Box::new(self))
    }

    /// Replaces each leaf, until the first error.
    pub fn try_map<U, E>(&self, f: &mut impl FnMut(&T) -> Result<U, E>) -> Result<Expr<U>, E> {
        Ok(match self {
            Self::Is(leaf) => Expr::Is(f(leaf)?),
            Self::Not(a) => a.try_map(f)?.negate(),
            Self::And(a, b) => a.try_map(f)?.and(b.try_map(f)?),
            Self::Or(a, b) => a.try_map(f)?.or(b.try_map(f)?),
            Self::Under(a) => a.try_map(f)?.under(),
        })
    }

    /// Calls `f` on each leaf.
    pub fn for_each(&self, f: &mut impl FnMut(&T)) {
        match self {
            Self::Is(leaf) => f(leaf),
            Self::Not(a) | Self::Under(a) => a.for_each(f),
            Self::And(a, b) | Self::Or(a, b) => {
                a.for_each(f);
                b.for_each(f);
            }
        }
    }
}

impl Formula {
    /// Reads a formula written by `me`. `find` looks up a tag or query, and must
    /// return `None` for the ones that `me` can't read.
    pub fn parse(
        text: &str,
        me: &Person,
        find: impl Fn(&Name) -> Option<Id>,
    ) -> Result<Self, SyntaxError> {
        if text.chars().count() > MAX_LENGTH {
            return Err(SyntaxError {
                position: MAX_LENGTH,
                message: format!("longer than {MAX_LENGTH} characters"),
            });
        }
        Self::parse_any_length(text, me, find)
    }

    fn parse_any_length(
        text: &str,
        me: &Person,
        find: impl Fn(&Name) -> Option<Id>,
    ) -> Result<Self, SyntaxError> {
        let error = |bytes: usize, message| SyntaxError {
            position: text[..bytes].chars().count(),
            message,
        };
        grammar::parse(text)
            .map_err(|(position, message)| error(position, message))?
            .try_map(&mut |word| {
                Condition::parse(&word.text, me, &find)
                    .map_err(|message| error(word.position, message))
            })
    }

    /// Writes the formula. `name` gives the full name of a tag or query, or `None`
    /// if the reader can't see it.
    pub fn display(&self, name: impl Fn(Id) -> Option<String>) -> String {
        self.write(Level::Or, &|id| {
            name(id).unwrap_or_else(|| "(unknown)".to_owned())
        })
    }

    /// The tags and queries in the formula.
    pub fn mentions(&self) -> BTreeSet<Id> {
        let mut ids = BTreeSet::new();
        self.for_each(&mut |condition| {
            if let Condition::Under(id) | Condition::Child(id) | Condition::Is(id) = condition {
                ids.insert(*id);
            }
        });
        ids
    }

    /// The text to store in the database. Tags and queries are mentioned by id, as if
    /// it was their name: `under:12`.
    pub fn to_stored(&self) -> String {
        self.display(|id| Some(id.to_string()))
    }

    /// Reads what [`Formula::to_stored`] writes. This can be a bit longer than what
    /// was typed, so the length isn't limited.
    pub fn from_stored(text: &str) -> Result<Self, SyntaxError> {
        Self::parse_any_length(text, &Person::Public, |name| {
            name.key.to_string().parse().ok()
        })
    }

    /// `level` is what surrounds the formula, which decides if it needs parentheses.
    fn write(&self, level: Level, name: &impl Fn(Id) -> String) -> String {
        let (own_level, text) = match self {
            Self::Is(condition) => return condition.write(name),
            Self::Not(a) => return format!("not {}", a.write(Level::Not, name)),
            Self::Under(a) => return format!("under:({})", a.write(Level::Or, name)),
            // "a and (b and c)" keeps its parentheses, to be read back the same.
            Self::And(a, b) => (
                Level::And,
                format!(
                    "{} and {}",
                    a.write(Level::And, name),
                    b.write(Level::Not, name)
                ),
            ),
            Self::Or(a, b) => (
                Level::Or,
                format!(
                    "{} or {}",
                    a.write(Level::Or, name),
                    b.write(Level::And, name)
                ),
            ),
        };
        if own_level < level {
            format!("({text})")
        } else {
            text
        }
    }
}

/// How tightly each operator binds, from least to most.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Level {
    Or,
    And,
    Not,
}
