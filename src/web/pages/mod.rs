//! The HTML of each page. `html!` escapes all the texts that it includes.

mod formula;
mod icon;
mod layout;
mod markdown;
mod object;
mod results;
mod search;
mod tree;

use maud::{Html, html};

use super::{
    address,
    place::{Place, Trail},
};
use crate::{
    editor::Editor,
    model::{Content, Object, Person},
    store::Entry,
    viewer::Viewer,
};
pub use layout::{Header, Page};
pub use object::object;
pub use search::{answer, search, syntax_error};
pub use tree::tree;

pub use icon::nametag;
use icon::trash_can;

/// One's own bookmarks that can't be reached from one's home.
const NOT_FILED: &str = "kind:bookmark owned-by:me not under:home";

/// How many there are, if there are any.
fn not_filed(viewer: &Viewer) -> Option<usize> {
    // Without a home of one's own, `home` would be the public one.
    viewer.own_home()?;
    let answer = viewer.search(&viewer.parse(NOT_FILED).ok()?)?;
    Some(answer.results.len()).filter(|count| *count > 0)
}

/// The tree is beside it, as on the other pages.
pub fn home(viewer: &Viewer) -> Page {
    let home = viewer.own_home();
    let is_empty = home.is_some_and(|home| viewer.inside(home).next().is_none());
    let contents = html! {
        @if viewer.person.is_user() {
            p {
                a href=(address::search("kind:bookmark")) { "All bookmarks" }
                @if let Some(count) = not_filed(viewer) {
                    ", " a href=(address::search(NOT_FILED)) { "Not filed (" (count) ")" }
                }
                ", " a href="/trash" { "Trash" }
            }
        }
        @if is_empty {
            p.info {
                "Your home is empty. To see tags, queries or bookmarks there, tag them with "
                code { "home" } "."
            }
        }
        h2 { "Latest bookmarks" }
        (list(viewer, &Trail::default(), viewer.latest_bookmarks(20)))
    };
    Page::new("Home", contents).with_tree_on_phones()
}

/// The title of a home. One's own is "My home", unless it was given another title.
fn home_title<'a>(viewer: &Viewer, home: &'a Entry) -> &'a str {
    let Object { title, owner, .. } = &home.object;
    let is_own = *owner == viewer.person && viewer.person.is_user();
    if is_own && *title == owner.to_string() {
        "My home"
    } else {
        title
    }
}

/// What the person can restore, or delete for good.
pub fn trash(editor: &Editor) -> Page {
    let entries: Vec<_> = editor.trash().collect();
    let contents = html! {
        h1 { "Trash (" (entries.len()) ")" }
        @if !entries.is_empty() { (empty_trash(editor, &entries)) }
        ul.entries {
            @for entry in entries {
                li {
                    span {
                        (entry.object.title) " "
                        span.info { "owned by " (person(editor.viewer, &entry.object.owner)) }
                    }
                    form action=(address::object_action(&entry.id.into(), "restore")) method="post" {
                        button { "Restore" }
                    }
                }
            }
        }
    };
    Page::new("Trash", contents)
}

/// Asks to confirm. Only deletes what the page shows, and not what others have put there
/// since.
fn empty_trash(editor: &Editor, entries: &[&Entry]) -> Html {
    let is_shared = |entry: &&&Entry| entry.object.owner != editor.viewer.person;
    let shared = entries.iter().filter(is_shared).count();
    let ids: Vec<_> = entries.iter().map(|entry| entry.id.to_string()).collect();
    html! {
        details.confirm {
            summary.button { (trash_can()) " Empty the trash" }
            form.warning action="/trash/empty" method="post" {
                p {
                    "Everything below (" (entries.len()) ") will be deleted for good. "
                    @if shared > 0 {
                        "This includes what others own with you (" (shared) "): they won't be able \
                         to restore it either. "
                    }
                    "This can't be undone."
                }
                input type="hidden" name="ids" value=(ids.join(" "));
                button.main { "Delete for good" }
            }
        }
    }
}

/// A list with a heading. `count` is its length, when `entries` are only a part of it.
/// `trail` is the path to the page where it is, included.
pub fn section<'a>(
    viewer: &Viewer,
    heading: &str,
    count: usize,
    trail: &Trail,
    entries: impl IntoIterator<Item = &'a Entry>,
) -> Html {
    html! {
        h2 { (heading) " (" (count) ")" }
        (list(viewer, trail, entries))
    }
}

/// `trail` is as in [`section`].
pub fn list<'a>(
    viewer: &Viewer,
    trail: &Trail,
    entries: impl IntoIterator<Item = &'a Entry>,
) -> Html {
    html! {
        ul.entries {
            @for entry in entries {
                @let place = Place { id: entry.id, via: trail.down_to(entry.id) };
                li {
                    (link(entry, place.via.clone())) " "
                    (summary(viewer, &place, entry))
                }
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

/// The same, for a tag or query inside `parent`, but only if it isn't obvious: at the
/// start of a path, or when the owner changes.
fn new_owner(object: &Object, parent: Option<&Object>) -> Option<&'static str> {
    // Bookmarks have no name, so no color either.
    let is_new = object.key().is_some() && parent.is_none_or(|it| it.owner != object.owner);
    is_new.then(|| owner_color(&object.owner))
}

/// The name of a user or group, which leads to their home, if it's visible.
fn person(viewer: &Viewer, person: &Person) -> Html {
    html! {
        @match viewer.home_of(person) {
            Some(home) => a href=(address::object(&home.into())) { (person) },
            None => (person),
        }
    }
}

/// Who added an object, as in [`person`].
pub fn creator(viewer: &Viewer, object: &Object) -> Html {
    person(viewer, &Person::User(object.creator.clone()))
}

/// Like `public/movies`, with the color of the owner. Nothing for bookmarks.
fn full_name(viewer: &Viewer, object: &Object) -> Html {
    html! {
        @if let Some(key) = object.key() {
            span class=(owner_color(&object.owner)) { (person(viewer, &object.owner)) "/" }
            (key)
        }
    }
}

fn summary(viewer: &Viewer, place: &Place, entry: &Entry) -> Html {
    let object = &entry.object;
    html! {
        @match &object.content {
            Content::Bookmark { url } => span.info {
                // Several bookmarks can have the same address.
                @let count = viewer.versions(entry);
                @if count > 1 {
                    a href=(address::versions(place)) { (count) " versions" } ", "
                }
                (url.host_str().unwrap_or_default()) ", " (object.created)
            },
            _ => span.bubble { (full_name(viewer, object)) },
        }
    }
}
