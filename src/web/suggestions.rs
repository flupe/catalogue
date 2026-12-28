//! What `app.js` can suggest while typing. It's all included in the page, so the
//! browser asks nothing more.
//!
//! Everything comes from what the person can see, including the names of people:
//! otherwise, anyone could list the users of the site.

use std::collections::BTreeSet;

use maud::{Html, html};
use serde::Serialize;

use crate::{
    error::Result,
    model::{Content, Id, Kind, Person},
    viewer::Viewer,
};

#[derive(Serialize)]
pub struct Suggestions {
    /// Like `~peio`.
    persons: Vec<String>,
    /// Like `@cinema`, and also `users` and `public`.
    groups: Vec<String>,
    tags: Vec<Tag>,
    queries: Vec<Query>,
    /// From the most recent.
    bookmarks: Vec<Bookmark>,
    /// Who is logged in, if someone is.
    me: Option<String>,
}

#[derive(Serialize)]
struct Tag {
    /// Short if it's enough: `movies` rather than `public/movies`.
    name: String,
    title: String,
    /// Can the person add it to things?
    usable: bool,
}

#[derive(Serialize)]
struct Query {
    /// As for tags.
    name: String,
    title: String,
}

#[derive(Serialize)]
struct Bookmark {
    /// Its page is `/o/{id}`.
    id: Id,
    title: String,
    /// Like `en.wikipedia.org`.
    site: String,
}

impl Suggestions {
    pub fn new(viewer: &Viewer) -> Result<Self> {
        let named = viewer.tags_and_queries()?;
        let mine: BTreeSet<_> = (named.iter().map(|entry| &entry.object))
            .filter(|object| object.owner == viewer.person)
            .filter_map(|object| object.key().map(ToString::to_string))
            .collect();
        let (mut tags, mut queries) = (vec![], vec![]);
        for object in named.iter().map(|entry| &entry.object) {
            let (Some(key), Some(full_name)) = (object.key(), object.full_name()) else {
                continue;
            };
            let key = key.to_string();
            // See `store::find`.
            let short = object.owner == viewer.person
                || object.owner == Person::Public && !mine.contains(&key);
            let name = if short { key } else { full_name };
            let title = object.title.clone();
            if object.kind() == Kind::Tag {
                let usable = viewer.can_change(object);
                tags.push(Tag {
                    name,
                    title,
                    usable,
                });
            } else {
                queries.push(Query { name, title });
            }
        }

        let bookmarks = viewer.bookmarks()?.into_iter().filter_map(|entry| {
            let Content::Bookmark { url } = &entry.object.content else {
                return None;
            };
            Some(Bookmark {
                id: entry.id,
                site: url.host_str().unwrap_or_default().to_owned(),
                title: entry.object.title,
            })
        });

        let mut people = viewer.people()?;
        people.extend(viewer.identities().iter().map(ToString::to_string));
        let (persons, groups) = (people.into_iter()).partition(|name| name.starts_with('~'));

        Ok(Self {
            persons,
            groups,
            tags,
            queries,
            bookmarks: bookmarks.collect(),
            me: (viewer.person.is_user()).then(|| viewer.person.to_string()),
        })
    }

    pub fn render(&self) -> Html {
        let json = serde_json::to_string(self).expect("this can always be written");
        // A title could contain "</script>".
        let json = json.replace('<', "\\u003c");
        html! {
            script type="application/json" id="suggestions" { (Html::from_already_escaped(json)) }
        }
    }
}
