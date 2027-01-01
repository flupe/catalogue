use super::*;
use crate::model::{Name, Person};

/// "movies" is known as 1, and "~lucas/films" as 2.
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
        "under:public/movies",
        "not child:~lucas/films",
        "is:public/movies or is:~lucas/films",
        "kind:tag or kind:query and not (kind:bookmark or kind:tag)",
        "kind:tag and (kind:query and kind:tag)",
        "(kind:tag or kind:query) and url:example.org",
        "url:\"x.org/a_(b)\" and url:github.com/sqlite",
        "after:2026-12-25 and before:30d or after:6m and before:1y",
        "created-by:~peio and owned-by:@cinema and readable-by:users",
        "under:(kind:tag or child:public/movies) and not under:(not under:(kind:query))",
        "owned-by:public and owned-by:@public and owned-by:@users",
    ];
    let different = [
        ("  UNDER:Movies ", "under:public/movies"),
        ("kind:tag kind:query", "kind:tag and kind:query"),
        ("not(kind:tag)kind:query", "not kind:tag and kind:query"),
        ("((kind:tag))", "kind:tag"),
        ("UNDER:( (kind:tag) )", "under:(kind:tag)"),
        ("after:25/12/2026", "after:2026-12-25"),
        ("url:X.org/", "url:x.org"),
        ("url:\"x.org/a b\"", "url:x.org/a%20b"),
        ("url:x.org/https://y.org", "url:x.org/https://y.org"),
        ("created-by:me", "created-by:~lucas"),
    ];
    let name = |id| Some(["public/movies", "~lucas/films"][id as usize - 1].to_owned());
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
        ("under:(kind:tag", 15, "a closing parenthesis"),
        ("under:()", 7, "expected a condition"),
        ("kind:tag)", 8, "expected"),
        ("url:\"x.org", 10, "a closing quote"),
        ("kind:tag é", 9, "did you mean under:é?"),
        ("not under:typo", 4, "unknown tag or query \"typo\""),
        ("before:2026-02-30", 0, "invalid date"),
        ("before:25/12/26", 0, "invalid date"),
        ("owned-by:lucas", 0, "invalid person"),
        ("owned-by:~", 0, "invalid person"),
        ("owned-by:@", 0, "invalid person"),
        ("owned-by:", 0, "nothing after"),
        ("kind:tag under: movies", 9, "without a space"),
        ("child:(kind:tag)", 6, "only under: can have parentheses"),
        ("typo:", 0, "unknown condition"),
        ("created-by:@cinema", 0, "not groups"),
        ("under:movies/old", 0, "invalid person"),
        ("under:public/a/b", 0, "invalid name"),
        ("colour:red", 0, "unknown condition"),
        ("url:https://x.org", 0, "without https://"),
        ("url:HTTP://x.org/a", 0, "without https://"),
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
    assert!(parse(&"under:(".repeat(MAX_LENGTH / 7)).is_err());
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
        ("X.org/a?page=2#top", "https://x.org/a?page=2", true),
        ("é.org/é", "https://é.org/é/b", true),
        ("x.org/%C3%A9", "https://x.org/é", true),
    ] {
        let prefix = UrlPrefix::parse(prefix).unwrap();
        assert_eq!(prefix.matches(&url.parse().unwrap()), expected, "{url}");
    }
}
