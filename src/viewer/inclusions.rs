//! Where an object is: the tags and queries that contain it.
//!
//! This follows the rules of docs/semantics.md in the other direction. `under:` goes
//! down from a tag, and this goes up from an object.
//!
//! This runs every query, but only on the object and on what may be above it, because
//! nothing else matters: see [`engine::search_among`].

use std::collections::{HashSet, VecDeque};

use rusqlite::Result;

use super::Viewer;
use crate::{
    engine,
    formula::{Condition, Formula},
    model::{Content, Id},
    store::Entry,
};

pub struct Inclusions {
    /// Those put on the object itself.
    pub tags: Vec<Entry>,
    /// The other tags that it's under, starting with the closest.
    pub inherited: Vec<Inherited>,
    /// The queries that have it in their results.
    pub queries: Vec<Entry>,
}

pub struct Inherited {
    pub tag: Entry,
    /// Title of a tag or open query that is directly in this tag, and that contains
    /// the object. There can be others.
    pub through: String,
}

impl Viewer<'_> {
    /// What contains an object, as far as this person can see.
    pub fn inclusions(&self, id: Id) -> Result<Inclusions> {
        let above = engine::all_above(self.db, id)?;
        let mut queries = vec![];
        for query in self.select("kind = 'query' ORDER BY title COLLATE NOCASE, id", &[])? {
            let results = Formula::Is(Condition::Child(query.id));
            // There are none if it's malformed.
            let answer = engine::search_among(self.db, self.today, &self.person, &results, &above)?
                .unwrap_or_default();
            queries.push((query, HashSet::<Id>::from_iter(answer.results)));
        }

        // Go up, starting from the object. Each step finds what directly contains
        // `inside`, and continues from there. Closed queries lead nowhere.
        let mut tags = vec![];
        let mut inherited = vec![];
        let mut found = HashSet::from([id]);
        let mut to_climb = VecDeque::from([(id, String::new())]);
        while let Some((inside, title)) = to_climb.pop_front() {
            for tag in self.tags_of(inside)? {
                if !found.insert(tag.id) {
                    continue;
                }
                to_climb.push_back((tag.id, tag.object.title.clone()));
                if inside == id {
                    tags.push(tag);
                } else {
                    let through = title.clone();
                    inherited.push(Inherited { tag, through });
                }
            }
            for (query, results) in &queries {
                let is_open = matches!(query.object.content, Content::Query { open: true, .. });
                if is_open && results.contains(&inside) && found.insert(query.id) {
                    to_climb.push_back((query.id, query.object.title.clone()));
                }
            }
        }

        queries.retain(|(query, results)| query.id != id && results.contains(&id));
        Ok(Inclusions {
            tags,
            inherited,
            queries: queries.into_iter().map(|(query, _)| query).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{model::Kind, store};

    /// Going up finds the same as going down, in the made-up catalogue.
    #[test]
    fn same_as_under_and_child() {
        let mut db = store::open_in_memory().unwrap().get().unwrap();
        db.execute_batch(include_str!("../sample.sql")).unwrap();
        let db = db.transaction().unwrap();
        for person in ["~lucas", "~peio", "public"] {
            let viewer = Viewer::new(&db, person.parse().unwrap(), date(2026, 12, 31)).unwrap();
            let all = viewer.select("true ORDER BY id", &[]).unwrap();
            for Entry { id, object, .. } in &all {
                let Inclusions {
                    tags,
                    inherited,
                    queries,
                } = viewer.inclusions(*id).unwrap();
                let tags = tags.into_iter().chain(inherited.into_iter().map(|i| i.tag));
                let up: HashSet<Id> = tags.chain(queries).map(|entry| entry.id).collect();
                let contains = |container: &&Entry| {
                    let condition = match container.object.kind() {
                        Kind::Bookmark => return false,
                        Kind::Tag => Condition::Under(container.id),
                        Kind::Query => Condition::Child(container.id),
                    };
                    let answer = viewer.search(&Formula::Is(condition)).unwrap();
                    container.id != *id && answer.unwrap_or_default().results.contains(id)
                };
                let down = all.iter().filter(contains).map(|entry| entry.id).collect();
                assert_eq!(up, down, "{} for {person}", object.title);
            }
        }
    }
}
