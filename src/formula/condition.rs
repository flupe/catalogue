//! What a single word of a formula means, like `under:movies`.

use super::{url_prefix::UrlPrefix, when::When};
use crate::model::{Id, Kind, Name, Person};

/// What a single word asks of an object. See the table in README.md.
///
/// Tags and queries are mentioned by id, so that they can be renamed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// Inside this tag or query, at any depth.
    Under(Id),
    /// Directly inside this tag or query.
    Child(Id),
    Kind(Kind),
    Url(UrlPrefix),
    Before(When),
    After(When),
    CreatedBy(String),
    OwnedBy(Person),
    ReadableBy(Person),
}

impl Condition {
    /// Interprets one word, like `under:movies`.
    pub(super) fn parse(
        word: &str,
        me: &Person,
        find: impl Fn(&Name) -> Option<Id>,
    ) -> Result<Self, String> {
        let Some((field, value)) = word.split_once(':') else {
            return Err(format!(
                "{word:?} is not a condition (searching for words is not possible yet); \
                 did you mean under:{word}?"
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
        Ok(match field.to_ascii_lowercase().as_str() {
            "under" => Self::Under(object()?),
            "child" => Self::Child(object()?),
            "kind" => Self::Kind(value.parse().map_err(|e| format!("{e}"))?),
            "url" => {
                Self::Url(UrlPrefix::parse(value).ok_or_else(|| {
                    format!("invalid address {value:?}; example: url:example.org")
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

    /// `name` gives the full name of a tag or query.
    pub(super) fn write(&self, name: &impl Fn(Id) -> String) -> String {
        match self {
            Self::Under(id) => format!("under:{}", name(*id)),
            Self::Child(id) => format!("child:{}", name(*id)),
            Self::Kind(kind) => format!("kind:{kind}"),
            Self::Url(prefix) => format!("url:{prefix}"),
            Self::Before(when) => format!("before:{when}"),
            Self::After(when) => format!("after:{when}"),
            Self::CreatedBy(user) => format!("created-by:u:{user}"),
            Self::OwnedBy(person) => format!("owned-by:{person}"),
            Self::ReadableBy(person) => format!("readable-by:{person}"),
        }
    }
}
