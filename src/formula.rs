//! The query language: its structure, and how to read and write it.
//!
//! Reading has two steps. `grammar` finds the structure: what `and`, `or`, `not`
//! and the parentheses apply to. Then `condition` interprets each word, like
//! `under:movies`.

use std::{collections::BTreeSet, fmt};

use jiff::{ToSpan, civil::Date};
use url::Url;

use crate::model::{Id, Kind, Name, Person};

/// Leaves of type `T`, combined with `and`, `or` and `not`.
///
/// The same structure is used twice, with different leaves: the words of the text,
/// then their meaning ([`Condition`]). [`Expr::try_map`] goes from one to the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr<T> {
    /// A leaf.
    Is(T),
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}

/// A formula that has been read successfully: a search, or the content of a query.
pub type Formula = Expr<Condition>;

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

/// A date in a formula. An age like `30d` is kept as it is, so that a saved query
/// follows the current date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    On(Date),
    DaysAgo(i32),
    MonthsAgo(i32),
    YearsAgo(i32),
}

/// What follows `url:`, a domain and the start of a path: `github.com/sqlite`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlPrefix {
    pub(crate) host: String,
    /// Without a final slash.
    pub(crate) path: String,
}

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

    /// Replaces each leaf, until the first error.
    pub fn try_map<U, E>(&self, f: &mut impl FnMut(&T) -> Result<U, E>) -> Result<Expr<U>, E> {
        Ok(match self {
            Self::Is(leaf) => Expr::Is(f(leaf)?),
            Self::Not(a) => a.try_map(f)?.negate(),
            Self::And(a, b) => a.try_map(f)?.and(b.try_map(f)?),
            Self::Or(a, b) => a.try_map(f)?.or(b.try_map(f)?),
        })
    }

    /// Calls `f` on each leaf.
    pub fn for_each(&self, f: &mut impl FnMut(&T)) {
        match self {
            Self::Is(leaf) => f(leaf),
            Self::Not(a) => a.for_each(f),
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
                condition(&word.text, me, &find).map_err(|message| error(word.position, message))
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
            if let Condition::Under(id) | Condition::Child(id) = condition {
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

/// Interprets one word, like `under:movies`.
fn condition(
    word: &str,
    me: &Person,
    find: impl Fn(&Name) -> Option<Id>,
) -> Result<Condition, String> {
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
        "under" => Condition::Under(object()?),
        "child" => Condition::Child(object()?),
        "kind" => Condition::Kind(match value.to_ascii_lowercase().as_str() {
            "bookmark" => Kind::Bookmark,
            "tag" => Kind::Tag,
            "query" => Kind::Query,
            _ => {
                return Err(format!(
                    "invalid kind {value:?}: expected bookmark, tag or query"
                ));
            }
        }),
        "url" => Condition::Url(
            UrlPrefix::parse(value)
                .ok_or_else(|| format!("invalid address {value:?}; example: url:example.org"))?,
        ),
        "before" => Condition::Before(When::parse(value)?),
        "after" => Condition::After(When::parse(value)?),
        "created-by" => match person()? {
            Person::User(name) => Condition::CreatedBy(name),
            _ => return Err("only users create objects, not groups".to_owned()),
        },
        "owned-by" => Condition::OwnedBy(person()?),
        "readable-by" => Condition::ReadableBy(person()?),
        _ => return Err(format!("unknown condition \"{field}:\"")),
    })
}

impl Condition {
    fn write(&self, name: &impl Fn(Id) -> String) -> String {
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

impl When {
    fn parse(s: &str) -> Result<Self, String> {
        let age = || {
            let unit = s.chars().last()?;
            let number = s.strip_suffix(unit)?;
            // At most 4 digits, so there is no overflow.
            if number.len() > 4 || !number.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let number = number.parse().ok()?;
            match unit {
                'd' => Some(Self::DaysAgo(number)),
                'm' => Some(Self::MonthsAgo(number)),
                'y' => Some(Self::YearsAgo(number)),
                _ => None,
            }
        };
        Date::strptime("%Y-%m-%d", s)
            .or_else(|_| Date::strptime("%d/%m/%Y", s))
            .ok()
            // "25/12/26" would be in the year 26.
            .filter(|date| date.year() >= 1000)
            .map(Self::On)
            .or_else(age)
            .ok_or_else(|| {
                format!("invalid date {s:?}; examples: 2026-12-25, 25/12/2026, 30d, 6m, 1y")
            })
    }

    pub fn date(self, today: Date) -> Date {
        match self {
            Self::On(date) => date,
            Self::DaysAgo(n) => today.saturating_sub(n.days()),
            Self::MonthsAgo(n) => today.saturating_sub(n.months()),
            Self::YearsAgo(n) => today.saturating_sub(n.years()),
        }
    }
}

impl fmt::Display for When {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::On(date) => write!(f, "{date}"),
            Self::DaysAgo(n) => write!(f, "{n}d"),
            Self::MonthsAgo(n) => write!(f, "{n}m"),
            Self::YearsAgo(n) => write!(f, "{n}y"),
        }
    }
}

impl UrlPrefix {
    fn parse(s: &str) -> Option<Self> {
        let url = if s.contains("://") {
            Url::parse(s)
        } else {
            Url::parse(&format!("https://{s}"))
        }
        .ok()?;
        Some(Self {
            host: url.host_str()?.to_owned(),
            path: path_and_query(&url).trim_end_matches('/').to_owned(),
        })
    }

    /// Accepts subdomains, and cuts paths between segments only: `github.com/sqlite`
    /// doesn't match `github.com/sqlitebrowser`.
    pub fn matches(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        let same_host = host
            .strip_suffix(&self.host)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'));
        same_host
            && path_and_query(url)
                .strip_prefix(&self.path)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
    }
}

fn path_and_query(url: &Url) -> &str {
    &url[url::Position::BeforePath..url::Position::AfterQuery]
}

impl fmt::Display for UrlPrefix {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { host, path } = self;
        if path.contains(['(', ')']) {
            write!(f, "\"{host}{path}\"")
        } else {
            write!(f, "{host}{path}")
        }
    }
}

mod grammar {
    //! From what binds least tightly to what binds most:
    //!
    //! ```text
    //! disjunction = conjunction { "or" conjunction }
    //! conjunction = operand { ["and"] operand }
    //! operand     = "not" operand | "(" disjunction ")" | word
    //! ```

    use winnow::{
        LocatingSlice, ModalParser, ModalResult, Parser, Stateful,
        ascii::multispace0,
        combinator::{alt, cut_err, delimited, eof, fail, not, preceded, repeat, terminated},
        error::{ContextError, StrContext, StrContextValue},
        stream::Location,
        token::{take_till, take_while},
    };

    use super::{Expr, MAX_NESTING};

    /// One word of the text, not interpreted yet: `under:movies`.
    pub struct Word {
        /// In bytes.
        pub position: usize,
        /// Without the quotes.
        pub text: String,
    }

    /// With the current nesting.
    type Input<'a> = Stateful<LocatingSlice<&'a str>, usize>;

    /// The error is its position in bytes, and a message.
    pub fn parse(text: &str) -> Result<Expr<Word>, (usize, String)> {
        delimited(
            multispace0,
            disjunction,
            eof.context(expected("a condition")),
        )
        .parse(Input {
            input: LocatingSlice::new(text),
            state: 0,
        })
        .map_err(|e| {
            let message = e.inner().to_string();
            // It has a second line if several things were expected.
            (e.offset(), message.replace('\n', ", "))
        })
    }

    fn expected(what: &'static str) -> StrContext {
        StrContext::Expected(StrContextValue::Description(what))
    }

    fn disjunction(input: &mut Input) -> ModalResult<Expr<Word>> {
        let first = conjunction.parse_next(input)?;
        let rest: Vec<_> =
            repeat(0.., preceded(keyword("or"), cut_err(conjunction))).parse_next(input)?;
        Ok(rest.into_iter().fold(first, Expr::or))
    }

    fn conjunction(input: &mut Input) -> ModalResult<Expr<Word>> {
        let first = operand.parse_next(input)?;
        let next = alt((preceded(keyword("and"), cut_err(operand)), operand));
        let rest: Vec<_> = repeat(0.., next).parse_next(input)?;
        Ok(rest.into_iter().fold(first, Expr::and))
    }

    fn operand(input: &mut Input) -> ModalResult<Expr<Word>> {
        input.state += 1;
        let result = if input.state > MAX_NESTING {
            cut_err(fail.context(expected("less nesting"))).parse_next(input)
        } else {
            operand_inside(input)
        };
        input.state -= 1;
        result
    }

    fn operand_inside(input: &mut Input) -> ModalResult<Expr<Word>> {
        alt((
            preceded(keyword("not"), cut_err(operand)).map(Expr::negate),
            delimited(
                symbol('('),
                cut_err(disjunction),
                cut_err(symbol(')')).context(expected("a closing parenthesis")),
            ),
            word.map(Expr::Is).context(expected("a condition")),
        ))
        .parse_next(input)
    }

    // The parsers below also skip the spaces that follow.

    fn symbol<'a>(c: char) -> impl ModalParser<Input<'a>, char, ContextError> {
        terminated(c, multispace0)
    }

    fn keyword<'a>(keyword: &'static str) -> impl ModalParser<Input<'a>, &'a str, ContextError> {
        terminated(bare, multispace0).verify(|s: &str| s.eq_ignore_ascii_case(keyword))
    }

    /// Quotes can be anywhere in a word: `url:"x.org/a_(b)"`.
    fn word(input: &mut Input) -> ModalResult<Word> {
        not(alt((keyword("and"), keyword("or"), keyword("not")))).parse_next(input)?;
        let position = input.current_token_start();
        let quoted = delimited(
            '"',
            take_till(0.., '"'),
            cut_err('"').context(expected("a closing quote")),
        );
        let parts: Vec<&str> = repeat(1.., alt((quoted, bare))).parse_next(input)?;
        multispace0.parse_next(input)?;
        Ok(Word {
            position,
            text: parts.concat(),
        })
    }

    fn bare<'a>(input: &mut Input<'a>) -> ModalResult<&'a str> {
        take_while(1.., |c: char| !c.is_whitespace() && !"()\"".contains(c)).parse_next(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "movies" is known as 1, and "u:lucas/films" as 2.
    fn find(name: &Name) -> Option<Id> {
        match (&name.owner, name.key.to_string().as_str()) {
            (None | Some(Person::Public), "movies") => Some(1),
            (Some(Person::User(user)), "films") if user == "lucas" => Some(2),
            _ => None,
        }
    }

    fn parse(text: &str) -> Result<Formula, SyntaxError> {
        Formula::parse(text, &Person::User("lucas".into()), find)
    }

    #[test]
    fn reads_and_writes() {
        let same = [
            "under:g:public/movies",
            "not child:u:lucas/films",
            "kind:tag or kind:query and not (kind:bookmark or kind:tag)",
            "kind:tag and (kind:query and kind:tag)",
            "(kind:tag or kind:query) and url:example.org",
            "url:\"x.org/a_(b)\" and url:github.com/sqlite",
            "after:2026-12-25 and before:30d or after:6m and before:1y",
            "created-by:u:peio and owned-by:g:cinema and readable-by:g:signed-users",
        ];
        let different = [
            ("  UNDER:Movies ", "under:g:public/movies"),
            ("kind:tag kind:query", "kind:tag and kind:query"),
            ("not(kind:tag)kind:query", "not kind:tag and kind:query"),
            ("((kind:tag))", "kind:tag"),
            ("after:25/12/2026", "after:2026-12-25"),
            ("url:https://X.org/", "url:x.org"),
            ("created-by:me", "created-by:u:lucas"),
        ];
        let name = |id| Some(["g:public/movies", "u:lucas/films"][id as usize - 1].to_owned());
        for (text, expected) in same.into_iter().map(|s| (s, s)).chain(different) {
            let formula = parse(text).unwrap();
            assert_eq!(formula.display(name), expected);
            assert_eq!(Formula::from_stored(&formula.to_stored()), Ok(formula));
        }
    }

    #[test]
    fn errors() {
        for (text, position, message) in [
            ("", 0, "expected a condition"),
            ("kind:tag and", 12, "expected a condition"),
            ("(kind:tag or", 12, "expected a condition"),
            ("or kind:tag", 0, "expected a condition"),
            ("(kind:tag", 9, "a closing parenthesis"),
            ("kind:tag)", 8, "expected"),
            ("url:\"x.org", 10, "a closing quote"),
            ("kind:tag é", 9, "did you mean under:é?"),
            ("not under:typo", 4, "unknown tag or query \"typo\""),
            ("before:2026-02-30", 0, "invalid date"),
            ("before:25/12/26", 0, "invalid date"),
            ("owned-by:lucas", 0, "invalid person"),
            ("created-by:g:cinema", 0, "not groups"),
            ("colour:red", 0, "unknown condition"),
        ] {
            let error = parse(text).unwrap_err();
            assert_eq!(error.position, position, "{text}: {error}");
            assert!(error.message.contains(message), "{text}: {error}");
            // Not repeated by each parenthesis.
            assert!(error.message.matches("a condition").count() <= 1, "{error}");
        }
    }

    #[test]
    fn deep_nesting() {
        let nested = |n| parse(&format!("{}kind:tag{}", "(".repeat(n), ")".repeat(n)));
        assert!(nested(MAX_NESTING - 1).is_ok());
        assert!(nested(MAX_NESTING).is_err());
        assert!(parse(&"(".repeat(MAX_LENGTH)).is_err());
        assert!(parse(&"not ".repeat(MAX_LENGTH / 4)).is_err());
        assert!(parse(&"kind:tag ".repeat(MAX_LENGTH / 9)).is_ok());
    }

    #[test]
    fn url_prefixes() {
        for (prefix, url, expected) in [
            ("sqlite.org", "https://sqlite.org/fts5.html", true),
            ("sqlite.org", "http://www.sqlite.org/", true),
            ("sqlite.org", "https://notsqlite.org/", false),
            (
                "github.com/sqlite",
                "https://github.com/sqlite/sqlite",
                true,
            ),
            ("github.com/sqlite/", "https://github.com/sqlite", true),
            (
                "github.com/sqlite",
                "https://github.com/sqlitebrowser",
                false,
            ),
            ("x.org/a", "https://x.org/a?page=2", true),
        ] {
            let prefix = UrlPrefix::parse(prefix).unwrap();
            assert_eq!(prefix.matches(&url.parse().unwrap()), expected, "{url}");
        }
    }
}
