//! What a single word of a formula means, like `under:movies`.

use super::{url_prefix::UrlPrefix, when::When};
use crate::model::{Id, Kind, Name, Person};

/// What a single word asks of an object. See the table in README.md.
///
/// Tags and queries are mentioned by id, so that they can be renamed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    /// Inside this tag or query, at any depth.
    Under(Id),
    /// Directly inside this tag or query.
    Child(Id),
    /// Of a given kind.
    Kind(Kind),
    /// Matching a given URL prefix.
    Url(UrlPrefix),
    /// Created before the given date.
    Before(When),
    /// Created after the given date.
    After(When),
    /// Created by a given user.
    CreatedBy(String),
    /// Owned by a specific person.
    OwnedBy(Person),
    /// Readable by a specific person.
    ReadableBy(Person),
}

impl Condition {
    /// Interprets one word, like `under:movies`.
    ///
    /// * `me` - The person whom this condition is parsed relative to.
    pub(super) fn parse(
        word: &str,
        me: &Person,
        find: impl Fn(&Name) -> Option<Id>,
    ) -> Result<Self, String> {
        let Some((field, value)) = word.split_once(':') else {
            return Err(format!("{word:?} is not a condition; did you mean under:{word}?"));
        };
        let object = || {
            let name: Name = value.parse().map_err(|e| format!("{e}"))?;
            // Doesn't say if it exists but can't be read.
            find(&name).ok_or_else(|| format!("unknown tag or query {value:?}"))
        };
        let person = || match (value.eq_ignore_ascii_case("me"), me) {
            (false, _) => value.parse().map_err(|e| format!("{e}")),
            (true, Person::User(_)) => Ok(me.clone()),
            (true, _) => Err("\"me\" is only possible when signed in".to_owned()),
        };
        Ok(match field.to_ascii_lowercase().as_str() {
            "under" => Self::Under(object()?),
            "child" => Self::Child(object()?),
            "kind" => Self::Kind(value.parse().map_err(|e| format!("{e}"))?),
            "url" => {
                Self::Url(UrlPrefix::parse(value).ok_or_else(|| {
                    format!("invalid address {value:?}; example, without https://: url:example.org")
                })?)
            }
            "before" => Self::Before(When::parse(value)?),
            "after" => Self::After(When::parse(value)?),
            "created-by" => match person()? {
                Person::User(name) => Self::CreatedBy(name),
                _ => return Err("only users create objects, not groups".to_owned()),
            },
            "owned-by" => Self::OwnedBy(person()?),
            "readable-by" => Self::ReadableBy(person()?),
            _ => return Err(format!("unknown condition \"{field}:\"")),
        })
    }

    /// What is before the `:`.
    pub fn field(&self) -> &'static str {
        match self {
            Self::Under(_)      => "under",
            Self::Child(_)      => "child",
            Self::Kind(_)       => "kind",
            Self::Url(_)        => "url",
            Self::Before(_)     => "before",
            Self::After(_)      => "after",
            Self::CreatedBy(_)  => "created-by",
            Self::OwnedBy(_)    => "owned-by",
            Self::ReadableBy(_) => "readable-by",
        }
    }

    /// `name` gives the full name of a tag or query.
    pub(super) fn write(&self, name: &impl Fn(Id) -> String) -> String {
        let field = self.field();
        match self {
            Self::Under(id) | Self::Child(id) => format!("{field}:{}", name(*id)),
            Self::Kind(kind) => format!("{field}:{kind}"),
            Self::Url(prefix) => format!("{field}:{prefix}"),
            Self::Before(when) | Self::After(when) => format!("{field}:{when}"),
            Self::CreatedBy(user) => format!("{field}:~{user}"),
            Self::OwnedBy(person) | Self::ReadableBy(person) => format!("{field}:{person}"),
        }
    }
}
