//! What a single word of a formula means, like `under:movies`.

use super::{url_prefix::UrlPrefix, when::When};
use crate::model::{Id, Kind, Name, Person};

/// What a single word asks of an object. See the table in docs/model.md.
///
/// Tags and queries are mentioned by id, so that they can be renamed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    /// Inside this tag or query, at any depth.
    Under(Id),
    /// Directly inside this tag or query.
    Child(Id),
    Has(Property),
}

/// What only depends on the object, and not on what contains it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Property {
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
    /// Exact match of tag or query (and NOT bookmark)
    Is(Id),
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
            return Err(format!(
                "{word:?} is not a condition; did you mean under:{word}?"
            ));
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
        Ok(Self::Has(match field.to_ascii_lowercase().as_str() {
            "under" | "child" | "kind" | "url" | "before" | "after" | "created-by" | "owned-by"
            | "readable-by"
                if value.is_empty() =>
            {
                return Err(format!(
                    "nothing after \"{field}:\"; its value must follow, without a space"
                ));
            }
            "under" => return Ok(Self::Under(object()?)),
            "is"    => return Ok(Self::Has(Property::Is(object()?))),
            "child" => return Ok(Self::Child(object()?)),
            "kind" => Property::Kind(value.parse().map_err(|e| format!("{e}"))?),
            "url" => Property::Url(UrlPrefix::parse(value).ok_or_else(|| {
                format!("invalid address {value:?}; example, without https://: url:example.org")
            })?),
            "before" => Property::Before(When::parse(value)?),
            "after" => Property::After(When::parse(value)?),
            "created-by" => match person()? {
                Person::User(name) => Property::CreatedBy(name),
                _ => return Err("only users create objects, not groups".to_owned()),
            },
            "owned-by" => Property::OwnedBy(person()?),
            "readable-by" => Property::ReadableBy(person()?),
            _ => return Err(format!("unknown condition \"{field}:\"")),
        }))
    }

    /// What is before the `:`.
    #[rustfmt::skip] // aligned
    pub fn field(&self) -> &'static str {
        match self {
            Self::Under(_) => "under",
            Self::Child(_) => "child",
            Self::Has(property) => match property {
                Property::Kind(_)       => "kind",
                Property::Url(_)        => "url",
                Property::Before(_)     => "before",
                Property::After(_)      => "after",
                Property::CreatedBy(_)  => "created-by",
                Property::OwnedBy(_)    => "owned-by",
                Property::ReadableBy(_) => "readable-by",
                Property::Is(_)         => "is",
            },
        }
    }

    /// `name` gives the full name of a tag or query.
    pub(super) fn write(&self, name: &impl Fn(Id) -> String) -> String {
        let value = match self {
            Self::Under(id) | Self::Child(id) => name(*id),
            Self::Has(property) => match property {
                Property::Kind(kind) => kind.to_string(),
                Property::Url(prefix) => prefix.to_string(),
                Property::Before(when) | Property::After(when) => when.to_string(),
                Property::CreatedBy(user) => format!("~{user}"),
                Property::Is(tag_or_query) => name(*tag_or_query),
                Property::OwnedBy(person) | Property::ReadableBy(person) => person.to_string(),
            },
        };
        format!("{}:{value}", self.field())
    }
}
