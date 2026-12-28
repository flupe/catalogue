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
use crate::{editor::Editor, error::Result, model::Content, store::Entry, viewer::Viewer};
pub use layout::{Header, Page};
pub use object::object;
pub use search::{answer, search, syntax_error};

pub fn home(viewer: &Viewer) -> Result<Page> {
    let contents = html! {
        (section("Tags", &Trail::default(), &viewer.top_tags()?))
        (section("Latest bookmarks", &Trail::default(), &viewer.latest_bookmarks(20)?))
        p {
            a href=(address::search("kind:bookmark")) { "All bookmarks" }
            @if viewer.person.is_user() { ", " a href="/trash" { "Trash" } }
        }
    };
    Ok(Page::new("Home", contents))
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

fn summary(entry: &Entry) -> Html {
    let object = &entry.object;
    html! {
        @match &object.content {
            Content::Bookmark { url } => span.info {
                (url.host_str().unwrap_or_default()) ", " (object.created)
            },
            _ => span.bubble { (object.full_name().unwrap_or_default()) },
        }
    }
}
