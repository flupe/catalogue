//! What `app.js` can suggest while typing. It's all included in the page, so the
//! browser asks nothing more.
//!
//! Everything comes from what the person can see, including the names of people:
//! otherwise, anyone could list the users of the site.

use std::collections::BTreeSet;

use maud::{Html, html};
use rusqlite::Result;
use serde::Serialize;

use crate::{
    model::{Kind, Person},
    viewer::Viewer,
};

#[derive(Serialize)]
pub struct Suggestions {
    /// The tags and queries.
    names: Vec<Name>,
    /// Like `u:peio` or `g:cinema`.
    people: BTreeSet<String>,
    /// If someone is logged in.
    me: Option<String>,
}

#[derive(Serialize)]
struct Name {
    /// Short if it's enough: `movies` rather than `g:public/movies`.
    name: String,
    title: String,
    /// Is it a tag that the person can add to things?
    usable: bool,
}

impl Suggestions {
    pub fn new(viewer: &Viewer) -> Result<Self> {
        let is_user = matches!(viewer.person, Person::User(_));
        let entries = viewer.tags_and_queries()?;
        let mine: BTreeSet<_> = (entries.iter().map(|entry| &entry.object))
            .filter(|object| object.owner == viewer.person)
            .filter_map(|object| object.key().map(ToString::to_string))
            .collect();
        let names = entries.iter().filter_map(|entry| {
            let object = &entry.object;
            let key = object.key()?.to_string();
            // See `store::find`.
            let short = object.owner == viewer.person
                || object.owner == Person::Public && !mine.contains(&key);
            Some(Name {
                name: if short { key } else { object.full_name()? },
                title: object.title.clone(),
                usable: object.kind() == Kind::Tag && viewer.can_change(object),
            })
        });
        let mut people = viewer.people()?;
        people.extend(viewer.identities().iter().map(ToString::to_string));
        Ok(Self {
            names: names.collect(),
            people,
            me: is_user.then(|| viewer.person.to_string()),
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
