//! Makes the graph from what is in the database.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rusqlite::{Result, Transaction};
use url::Url;

use super::{
    Graph, Set,
    results::{Results, run_queries},
};
use crate::{
    model::{Content, Id, Key, Person},
    store::{self, Entry},
};

impl Graph {
    /// Reads all that is needed, and runs the saved queries.
    pub fn load(db: &Transaction, today: Date) -> Result<Self> {
        let (objects, trash) = store::objects(db)?;
        let objects: BTreeMap<Id, _> = (objects.into_iter())
            .map(|entry| (entry.id, entry))
            .collect();
        let opened = (objects.values())
            .filter(|entry| match entry.object.content {
                Content::Bookmark { .. } => false,
                Content::Tag { .. } => true,
                Content::Query { open, .. } => open,
            })
            .map(|entry| entry.id as u64)
            .collect();
        let mut named: HashMap<Person, HashMap<Key, Id>> = HashMap::new();
        let mut addresses: HashMap<Url, Vec<Id>> = HashMap::new();
        for Entry { id, object, .. } in objects.values() {
            if let Some(key) = object.key() {
                let names = named.entry(object.owner.clone()).or_default();
                names.insert(key.clone(), *id);
            }
            if let Content::Bookmark { url } = &object.content {
                addresses.entry(url.clone()).or_default().push(*id);
            }
        }
        let mut tagged: HashMap<Id, Set> = HashMap::new();
        for (tag, target) in store::taggings(db)? {
            tagged.entry(tag).or_default().insert(target as u64);
        }
        let mut groups: HashMap<String, Vec<Person>> = HashMap::new();
        for (user, group) in store::groups(db)? {
            groups.entry(user).or_default().push(group);
        }

        let mut graph = Self {
            today,
            objects,
            trash,
            named,
            addresses,
            tagged,
            opened,
            groups,
            certain: Results::new(),
            possible: Results::new(),
        };
        (graph.certain, graph.possible) = run_queries(&graph);
        Ok(graph)
    }
}
