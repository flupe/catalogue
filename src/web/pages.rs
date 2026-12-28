//! The HTML of each page. `html!` escapes all the texts that it includes.

use maud::{DOCTYPE, Html, html};
use rusqlite::Result;
use url::form_urlencoded;

use super::Visitor;
use crate::{
    engine::{Answer, Error},
    formula::{Condition, Formula},
    model::{Content, Id, Kind, Person},
    store::Entry,
    viewer::Viewer,
};

const PAGE_SIZE: usize = 50;
const MAX_UNDECIDED: usize = 20;

/// The contents of a page, without what they all share.
pub struct Page {
    title: String,
    /// The text of the search field.
    search: String,
    contents: Html,
}

impl Page {
    fn new(title: &str, contents: Html) -> Self {
        Self {
            title: title.to_owned(),
            search: String::new(),
            contents,
        }
    }

    /// A page with only a sentence.
    pub fn message(text: &str) -> Self {
        Self::new(text, html! { p { (text) } })
    }

    /// The whole page, as shown to this person.
    pub fn render(&self, visitor: &Visitor) -> Html {
        html! {
            (DOCTYPE)
            html lang="en" {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    title { (self.title) " - Catalogue" }
                    link rel="stylesheet" href="/style.css";
                }
                body {
                    header {
                        a href="/" { "Catalogue" }
                        form action="/search" {
                            input type="search" name="q" value=(self.search) aria-label="Search"
                                placeholder="under:movies after:30d" autocomplete="off"
                                spellcheck="false";
                            button { "Search" }
                        }
                        (account(visitor))
                    }
                    main { (self.contents) }
                }
            }
        }
    }
}

fn account(visitor: &Visitor) -> Html {
    html! {
        @if visitor.site.can_login {
            @if let Person::User(name) = &visitor.person {
                form.account action="/logout" method="post" {
                    span { (name) }
                    button { "Log out" }
                }
            } @else {
                a href=(address("/login", &[("to", &visitor.address)])) { "Log in" }
            }
        }
    }
}

pub fn home(viewer: &Viewer) -> Result<Page> {
    let contents = html! {
        (section("Tags", &viewer.top_tags()?))
        (section("Latest bookmarks", &viewer.latest_bookmarks(20)?))
        p { a href=(search_address("kind:bookmark", 1)) { "All bookmarks" } }
    };
    Ok(Page::new("Home", contents))
}

/// The page of a bookmark, tag or query.
pub fn object(viewer: &Viewer, entry: &Entry, page: usize) -> Result<Page> {
    let object = &entry.object;
    let tags = viewer.tags_of(entry.id)?;
    let contents = html! {
        h1 { (object.title) }
        p.info {
            (object.kind())
            @if let Some(name) = object.full_name() { " " (name) }
            ", owned by " (object.owner) ", added by u:" (object.creator)
            " on " (object.created)
        }
        @if !tags.is_empty() {
            p.tags { "In: " @for tag in &tags { (link(tag)) } }
        }
        @if !entry.description.is_empty() {
            div.description { (entry.description) }
        }
        @match &object.content {
            Content::Bookmark { url } => (bookmark(viewer, entry.id, url.as_str())?),
            Content::Tag { .. } => (inside(viewer, entry, page)?),
            Content::Query { formula, open, .. } => {
                (query(viewer, formula, *open)?)
                (inside(viewer, entry, page)?)
            }
        }
    };
    Ok(Page::new(&object.title, contents))
}

fn bookmark(viewer: &Viewer, id: Id, url: &str) -> Result<Html> {
    let others = viewer.same_address(id, url)?;
    // Other addresses, like "javascript:", could be dangerous to follow.
    let is_web = url.starts_with("https://") || url.starts_with("http://");
    Ok(html! {
        p {
            @if is_web { a href=(url) rel="noreferrer" { (url) } } @else { (url) }
        }
        (section("Other bookmarks with the same address", &others))
    })
}

fn query(viewer: &Viewer, formula: &Formula, open: bool) -> Result<Html> {
    Ok(html! {
        @if let Some(text) = viewer.display(formula)? {
            p { code { (text) } " " a href=(search_address(&text, 1)) { "Search" } }
        } @else {
            p.info { "Its formula mentions things that you can't see." }
        }
        @if open {
            p.info { "Open: its results also belong to its tags." }
        }
    })
}

/// What a tag or query contains.
fn inside(viewer: &Viewer, entry: &Entry, page: usize) -> Result<Html> {
    let Some(children) = answer(viewer, &Formula::Is(Condition::Child(entry.id)))? else {
        return Ok(broken());
    };
    let under = answer(viewer, &Formula::Is(Condition::Under(entry.id)))?.unwrap_or_default();
    let name = entry.object.full_name().unwrap_or_default();
    let page_address = |page| format!("/o/{}?page={page}", entry.id);
    Ok(html! {
        @if children == Answer::default() { p.info { "Nothing here." } }
        @if under.results.len() > children.results.len() {
            p {
                a href=(search_address(&format!("under:{name}"), 1)) {
                    "Everything under it (" (under.results.len()) ")"
                }
            }
        }
        (results(viewer, &children, page, page_address)?)
    })
}

pub fn search(viewer: &Viewer, text: &str, page: usize) -> Result<Page> {
    if text.trim().is_empty() {
        return Ok(Page::new("Search", html! {}));
    }
    let contents = match viewer.parse(text)? {
        Err(error) => {
            // On one line, so that the arrow is under the problem.
            let line = text.replace(char::is_whitespace, " ");
            html! {
                div.warning {
                    pre { (line) "\n" (" ".repeat(error.position)) "^" }
                    p { (error.message) }
                }
            }
        }
        Ok(formula) => match answer(viewer, &formula)? {
            None => broken(),
            Some(answer) => {
                let count = answer.results.len();
                html! {
                    p.info { (count) @if count == 1 { " result" } @else { " results" } }
                    (results(viewer, &answer, page, |page| search_address(text, page))?)
                }
            }
        },
    };
    Ok(Page {
        title: text.to_owned(),
        search: text.to_owned(),
        contents,
    })
}

/// `None` if the formula is malformed.
fn answer(viewer: &Viewer, formula: &Formula) -> Result<Option<Answer>> {
    match viewer.search(formula) {
        Ok(answer) => Ok(Some(answer)),
        Err(Error::Malformed) => Ok(None),
        Err(Error::Database(error)) => Err(error),
    }
}

fn broken() -> Html {
    html! {
        p.warning {
            "This is broken: it mentions something that doesn't exist, that its owner \
             can't read, or another broken query."
        }
    }
}

/// One page of the results, then what is undecided. `address` is the one of each
/// page.
fn results(
    viewer: &Viewer,
    answer: &Answer,
    page: usize,
    address: impl Fn(usize) -> String,
) -> Result<Html> {
    let pages = answer.results.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let shown = viewer.sorted(&answer.results, (page - 1) * PAGE_SIZE, PAGE_SIZE)?;
    let of_kind = |kind| {
        shown
            .iter()
            .filter(move |entry| entry.object.kind() == kind)
    };
    let undecided = viewer.sorted(&answer.undecided, 0, MAX_UNDECIDED)?;
    Ok(html! {
        (section("Tags", of_kind(Kind::Tag)))
        (section("Queries", of_kind(Kind::Query)))
        (section("Bookmarks", of_kind(Kind::Bookmark)))
        @if pages > 1 {
            nav {
                @if page > 1 { a href=(address(page - 1)) { "Previous" } }
                "Page " (page) " of " (pages)
                @if page < pages { a href=(address(page + 1)) { "Next" } }
            }
        }
        @if !undecided.is_empty() {
            div.warning {
                (section(&format!("Undecided ({})", answer.undecided.len()), &undecided))
                @if answer.undecided.len() > undecided.len() {
                    p.info { "and " (answer.undecided.len() - undecided.len()) " others" }
                }
                p { "A query contradicts itself, so we can't say if these are results." }
            }
        }
    })
}

/// A list with a heading, or nothing if it's empty.
fn section<'a>(heading: &str, entries: impl IntoIterator<Item = &'a Entry>) -> Html {
    let mut entries = entries.into_iter().peekable();
    html! {
        @if entries.peek().is_some() {
            h2 { (heading) }
            ul { @for entry in entries { li { (link(entry)) " " (summary(entry)) } } }
        }
    }
}

fn link(entry: &Entry) -> Html {
    html! { a href={ "/o/" (entry.id) } { (entry.object.title) } }
}

fn summary(entry: &Entry) -> Html {
    let object = &entry.object;
    html! {
        span.info {
            @match &object.content {
                Content::Bookmark { url } => {
                    (url.host_str().unwrap_or_default()) ", " (object.created)
                }
                _ => (object.full_name().unwrap_or_default()),
            }
        }
    }
}

fn search_address(formula: &str, page: usize) -> String {
    let page = page.to_string();
    let parameters = [("q", formula), ("page", &page)];
    // The first page doesn't need its number.
    address("/search", &parameters[..if page == "1" { 1 } else { 2 }])
}

/// An address with parameters, like `/search?q=kind%3Atag`.
fn address(path: &str, parameters: &[(&str, &str)]) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(parameters)
        .finish();
    format!("{path}?{query}")
}
