//! Where an object is: the tags and queries that contain it.
//!
//! This follows the rules of docs/semantics.md in the other direction. `under:` goes
//! down from a tag, and this goes up from an object.

use std::collections::{HashSet, VecDeque};

use rusqlite::Result;

use super::Viewer;
use crate::{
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
        let mut queries = self.select("kind = 'query' ORDER BY title COLLATE NOCASE, id", &[])?;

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
            for query in &queries {
                let is_open = matches!(query.object.content, Content::Query { open: true, .. });
                if is_open && self.graph.is_result(inside, query.id) && found.insert(query.id) {
                    to_climb.push_back((query.id, query.object.title.clone()));
                }
            }
        }

        queries.retain(|query| query.id != id && self.graph.is_result(id, query.id));
        Ok(Inclusions {
            tags,
            inherited,
            queries,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        engine::Graph,
        formula::{Condition, Formula},
        model::Kind,
        store,
    };

    /// Going up finds the same as going down, in the made-up catalogue.
    #[test]
    fn same_as_under_and_child() {
        let mut db = store::open_in_memory().unwrap().get().unwrap();
        db.execute_batch(include_str!("../sample.sql")).unwrap();
        let db = db.transaction().unwrap();
        let graph = Graph::load(&db, date(2026, 12, 31)).unwrap();
        for person in ["~lucas", "~peio", "public"] {
            let viewer = Viewer::new(&db, &graph, person.parse().unwrap()).unwrap();
            let all = viewer.select("true ORDER BY id", &[]).unwrap();
            // The database and the graph agree on what can be read.
            let is_tag = Formula::Is(Condition::Kind(Kind::Tag));
            let anything = viewer.search(&is_tag.clone().or(is_tag.negate())).unwrap();
            let ids: Vec<Id> = all.iter().map(|entry| entry.id).collect();
            assert_eq!(anything.results, ids);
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
                    let answer = viewer.search(&Formula::Is(condition));
                    container.id != *id && answer.unwrap_or_default().results.contains(id)
                };
                let down = all.iter().filter(contains).map(|entry| entry.id).collect();
                assert_eq!(up, down, "{} for {person}", object.title);
            }
        }
    }
}
