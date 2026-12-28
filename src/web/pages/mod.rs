//! The HTML of each page. `html!` escapes all the texts that it includes.

mod layout;
mod object;
mod results;
mod search;

use maud::{Html, html};

use super::address;
use crate::{editor::Editor, error::Result, model::Content, store::Entry, viewer::Viewer};
pub use layout::{Header, Page};
pub use object::object;
pub use search::{answer, search, syntax_error};

pub fn home(viewer: &Viewer) -> Result<Page> {
    let contents = html! {
        (section("Tags", &viewer.top_tags()?))
        (section("Latest bookmarks", &viewer.latest_bookmarks(20)?))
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
        ul {
            @for entry in &entries {
                li {
                    form action=(address::object_action(entry.id, "restore")) method="post" {
                        button { "Restore" }
                        span {
                            (entry.object.title) " "
                            span.info { "owned by " (entry.object.owner) }
                        }
                    }
                }
            }
        }
    };
    Ok(Page::new("Trash", contents))
}

/// A list with a heading, or nothing if it's empty.
pub fn section<'a>(heading: &str, entries: impl IntoIterator<Item = &'a Entry>) -> Html {
    let mut entries = entries.into_iter().peekable();
    html! {
        @if entries.peek().is_some() {
            h2 { (heading) }
            ul { @for entry in entries { li { (link(entry)) " " (summary(entry)) } } }
        }
    }
}

pub fn link(entry: &Entry) -> Html {
    html! { a href=(address::object(entry.id)) { (entry.object.title) } }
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
