//! The HTML of each page. `html!` escapes all the texts that it includes.

mod layout;
mod markdown;
mod object;
mod results;
mod search;

use maud::{Html, html};

use super::{
    address,
    place::{Place, Trail},
};
use crate::{
    editor::Editor,
    engine::Answer,
    error::Result,
    formula::{Condition, Formula},
    model::{Content, Object, Person},
    store::Entry,
    viewer::Viewer,
};
pub use layout::{Header, Page};
pub use object::object;
pub use search::{answer, search, syntax_error};

/// More than this is only on the page of the home.
const MAX_IN_HOME: usize = 30;

pub fn home(viewer: &Viewer) -> Result<Page> {
    let homes = viewer.homes()?;
    let mut contents = vec![];
    for home in &homes {
        contents.push(in_home(viewer, home)?);
    }
    let not_filed = viewer.not_filed()?.results.len();
    let contents = html! {
        @for home in &contents { (home) }
        @if not_filed > 0 {
            p { a href=(address::not_filed(1)) { "Not filed (" (not_filed) ")" } }
        }
        (section("Latest bookmarks", &Trail::default(), &viewer.latest_bookmarks(20)?))
        p {
            a href=(address::search("kind:bookmark")) { "All bookmarks" }
            @if viewer.person.is_user() { ", " a href="/trash" { "Trash" } }
        }
    };
    Ok(Page::new("Home", contents))
}

/// What is directly inside a home, or nothing if it's empty, unless it's one's own.
fn in_home(viewer: &Viewer, home: &Entry) -> Result<Html> {
    let inside = Formula::Is(Condition::Child(home.id));
    let inside = viewer.search(&inside)?.unwrap_or_default().results;
    let shown = viewer.sorted(&inside, 0, MAX_IN_HOME)?;
    let is_own = home.object.owner == viewer.person && viewer.person.is_user();
    let trail = [home.id].into_iter().collect();
    // Unless it was given another title.
    let has_first_title = home.object.title == home.object.owner.to_string();
    let title = if is_own && has_first_title {
        "My home"
    } else {
        &home.object.title
    };
    Ok(html! {
        @if is_own || !shown.is_empty() {
            h2 class=(owner_color(&home.object.owner)) {
                a href=(address::object(&home.id.into())) { (title) }
            }
            div.in-home {
                @if shown.is_empty() {
                    p.info {
                        "This is your home. To see tags, queries or bookmarks here, tag them with "
                        code { "home" } "."
                    }
                }
                (list(&trail, &shown))
                @if inside.len() > shown.len() {
                    p.info { "and " (inside.len() - shown.len()) " others" }
                }
            }
        }
    })
}

/// What belongs to the person, but can't be reached from their home.
pub fn not_filed(viewer: &Viewer, page: usize) -> Result<Page> {
    let answer = viewer.not_filed()?;
    let contents = html! {
        h1 { "Not filed" }
        p.info { "What you own, but can't be reached from your home." }
        @if answer == Answer::default() { p.info { "Nothing here." } }
        (results::results(viewer, &answer, page, address::not_filed)?)
    };
    Ok(Page::new("Not filed", contents))
}

/// What the person can restore.
pub fn trash(editor: &Editor) -> Result<Page> {
    let entries = editor.trash()?;
    let contents = html! {
        h1 { "Trash" }
        @if entries.is_empty() { p.info { "Nothing here." } }
        ul.entries {
            @for entry in &entries {
                li {
                    span {
                        (entry.object.title) " "
                        span.info { "owned by " (entry.object.owner) }
                    }
                    form action=(address::object_action(&entry.id.into(), "restore")) method="post" {
                        button { "Restore" }
                    }
                }
            }
        }
    };
    Ok(Page::new("Trash", contents))
}

/// A list with a heading, or nothing if it's empty. `trail` is the path to the page
/// where it is, included.
pub fn section<'a>(
    heading: &str,
    trail: &Trail,
    entries: impl IntoIterator<Item = &'a Entry>,
) -> Html {
    let mut entries = entries.into_iter().peekable();
    html! {
        @if entries.peek().is_some() {
            h2 { (heading) }
            (list(trail, entries))
        }
    }
}

/// `trail` is as in [`section`].
pub fn list<'a>(trail: &Trail, entries: impl IntoIterator<Item = &'a Entry>) -> Html {
    html! {
        ul.entries {
            @for entry in entries {
                li { (link(entry, trail.down_to(entry.id))) " " (summary(entry)) }
            }
        }
    }
}

/// `via` is the path to this object. See `place.rs`.
pub fn link(entry: &Entry, via: Trail) -> Html {
    let place = Place { id: entry.id, via };
    html! { a href=(address::object(&place)) { (entry.object.title) } }
}

/// The classes that give a text the color of an owner.
fn owner_color(owner: &Person) -> &'static str {
    match owner {
        Person::User(_) => "owner user",
        Person::Group(_) => "owner group",
        Person::SignedUsers => "owner users",
        Person::Public => "owner public",
    }
}

/// Like `public/movies`, with the color of the owner. Nothing for bookmarks.
fn full_name(object: &Object) -> Html {
    html! {
        @if let Some(key) = object.key() {
            span class=(owner_color(&object.owner)) { (object.owner) "/" } (key)
        }
    }
}

fn summary(entry: &Entry) -> Html {
    let object = &entry.object;
    html! {
        @match &object.content {
            Content::Bookmark { url } => span.info {
                (url.host_str().unwrap_or_default()) ", " (object.created)
            },
            _ => span.bubble { (full_name(object)) },
        }
    }
}
