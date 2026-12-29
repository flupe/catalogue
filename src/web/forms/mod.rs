//! The forms: their HTML, what they contain, and what it means. What they do is in
//! `actions.rs`.

mod fields;
mod import;
mod inputs;
mod object;
mod read;
mod settings;

use maud::{Html, html};

use super::{
    address,
    pages::{Page, creator, link, nametag},
    place::{Place, Trail},
};
use crate::{store::Entry, viewer::Viewer};
pub use fields::{Button, Fields, See};
pub use import::{ImportForm, import_file};
use inputs::{completed, default_button, message, tags};
pub use object::{ObjectForm, Purpose};
pub use read::{Failure, Problem, Tags};
pub use settings::Settings;

/// On the page of each object.
pub fn add_tags(place: &Place) -> Html {
    html! {
        form.add action=(address::object_action(place, "tag")) method="post" {
            (completed(html! {
                input name="tags" data-complete="tag" autocomplete="off" spellcheck="false"
                    aria-label="Add tags" placeholder="tag" required;
            }))
            button { (nametag()) " Tag" }
        }
    }
}

/// The same, when something is wrong.
pub fn add_tags_again(entry: &Entry, place: &Place, typed: &str, problem: &Problem) -> Page {
    let heading = format!("Tag {}", entry.object.title);
    let contents = html! {
        h1 { (heading) }
        (message(Some(problem)))
        form.fields action=(address::object_action(place, "tag")) method="post" {
            (default_button())
            (tags("", typed, Some(problem)))
            div.actions {
                button.main name="do" value=(Button::Save) { "Tag" }
                a href=(address::object(place)) { "Cancel" }
            }
        }
    };
    Page::new(&heading, contents).without_tree()
}

/// The address of a new bookmark is already known. The form keeps what was typed.
pub fn already_there(viewer: &Viewer, fields: &Fields, existing: &[&Entry]) -> Page {
    let (see, create) = (fields.see.to_string(), fields.creates_tags().to_string());
    let contents = html! {
        h1 { "This address is already here" }
        form.fields action="/add" method="post" {
            @for (name, value) in [
                ("url", fields.url.as_str()), ("title", &fields.title), ("tags", &fields.tags),
                ("description", &fields.description), ("owner", &fields.owner), ("see", &see),
                ("people", &fields.people), ("create", &create),
            ] {
                input type="hidden" name=(name) value=(value);
            }
            ul.entries {
                @for entry in existing {
                    li {
                        span {
                            (link(entry, Trail::default())) " " span.info { "by " (creator(viewer, &entry.object)) }
                        }
                        @if !fields.tags.trim().is_empty() {
                            button name="do" value=(Button::AddTagsTo(entry.id)) {
                                "Add my tags to it"
                            }
                        }
                    }
                }
            }
            div.actions { button name="do" value=(Button::Separate) { "Add a separate bookmark" } }
            p.help { "A separate bookmark has its own title, description and readers." }
        }
    };
    Page::new("Already there", contents).without_tree()
}
