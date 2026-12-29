//! Where an object is: the tags and queries that contain it.
//!
//! This follows the rules of docs/semantics.md in the other direction. `under:` goes
//! down from a tag, and this goes up from an object.

use std::collections::{HashSet, VecDeque};

use super::{Viewer, by_title};
use crate::{
    model::{Content, Id, Kind},
    store::Entry,
};

pub struct Inclusions<'a> {
    /// Those put on the object itself.
    pub tags: Vec<&'a Entry>,
    /// The other tags that it's under, starting with the closest.
    pub inherited: Vec<Inherited<'a>>,
    /// The queries that have it in their results.
    pub queries: Vec<&'a Entry>,
}

pub struct Inherited<'a> {
    pub tag: &'a Entry,
    /// Title of a tag or open query that is directly in this tag, and that contains
    /// the object. There can be others.
    pub through: &'a str,
}

impl<'a> Viewer<'a> {
    /// What contains an object, as far as this person can see.
    pub fn inclusions(&self, id: Id) -> Inclusions<'a> {
        let mut queries = self.tags_and_queries();
        queries.retain(|entry| entry.object.kind() == Kind::Query);
        queries.sort_by_cached_key(|query| by_title(query));

        // Go up, starting from the object. Each step finds what directly contains
        // `inside`, and continues from there. Closed queries lead nowhere.
        let mut tags = vec![];
        let mut inherited = vec![];
        let mut found = HashSet::from([id]);
        let mut to_climb = VecDeque::from([(id, "")]);
        while let Some((inside, title)) = to_climb.pop_front() {
            for tag in self.tags_of(inside) {
                if !found.insert(tag.id) {
                    continue;
                }
                to_climb.push_back((tag.id, &tag.object.title));
                if inside == id {
                    tags.push(tag);
                } else {
                    let through = title;
                    inherited.push(Inherited { tag, through });
                }
            }
            for query in &queries {
                let is_open = matches!(query.object.content, Content::Query { open: true, .. });
                if is_open && self.view.is_result(inside, query.id) && found.insert(query.id) {
                    to_climb.push_back((query.id, &query.object.title));
                }
            }
        }

        queries.retain(|query| query.id != id && self.view.is_result(id, query.id));
        Inclusions {
            tags,
            inherited,
            queries,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        engine::Graph,
        formula::{Condition, Formula},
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
            let viewer = Viewer::new(&db, &graph, person.parse().unwrap());
            let all: Vec<_> = viewer.view.all().collect();
            // The database and the graph agree on what can be read.
            let identities = viewer.identities();
            for entry in store::objects(&db).unwrap() {
                let saved = store::get(&db, identities, entry.id).unwrap();
                assert_eq!(viewer.get(entry.id).is_some(), saved.is_some());
            }
            for Entry { id, object, .. } in &all {
                let Inclusions {
                    tags,
                    inherited,
                    queries,
                } = viewer.inclusions(*id);
                let tags = tags.into_iter().chain(inherited.into_iter().map(|i| i.tag));
                let up: HashSet<Id> = tags.chain(queries).map(|entry| entry.id).collect();
                let contains = |container: &&&Entry| {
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
