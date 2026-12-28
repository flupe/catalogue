//! The hierarchy of tags and queries, as folders to browse. It only follows the
//! taggings: what is inside a query is known by running it.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{Result, params_from_iter};

use super::Viewer;
use crate::{
    formula::{Condition, Formula},
    model::{Id, Kind},
    store::Entry,
};

pub struct Hierarchy {
    pub homes: Vec<Entry>,
    /// All the tags and queries.
    pub folders: HashMap<Id, Entry>,
    /// The tags and queries directly inside each tag: tags first, then by title.
    inside: HashMap<Id, Vec<Id>>,
}

impl Hierarchy {
    pub fn load(viewer: &Viewer) -> Result<Self> {
        let folders = viewer.tags_and_queries()?.into_iter();
        let mut hierarchy = Self {
            homes: viewer.homes()?,
            folders: folders.map(|entry| (entry.id, entry)).collect(),
            inside: HashMap::new(),
        };
        let mut taggings = viewer.db.prepare_cached(&format!(
            "WITH folder AS (SELECT id FROM object WHERE {} AND kind <> 'bookmark')
             SELECT tag, target FROM tagging
               WHERE tag IN (SELECT id FROM folder) AND target IN (SELECT id FROM folder)",
            viewer.readable(),
        ))?;
        for row in taggings.query_map(params_from_iter(viewer.identities()), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })? {
            let (tag, target) = row?;
            hierarchy.inside.entry(tag).or_default().push(target);
        }
        for ids in hierarchy.inside.values_mut() {
            sort(&hierarchy.folders, ids);
        }
        Ok(hierarchy)
    }

    pub fn is_home(&self, id: Id) -> bool {
        self.homes.iter().any(|home| home.id == id)
    }

    /// The tags and queries directly inside a tag.
    pub fn inside_tag(&self, id: Id) -> &[Id] {
        self.inside.get(&id).map_or(&[], Vec::as_slice)
    }

    /// The tags and queries in the results of a query, by running it.
    pub fn inside_query(&self, viewer: &Viewer, id: Id) -> Result<Vec<Id>> {
        let is_bookmark = Formula::Is(Condition::Kind(Kind::Bookmark));
        let results = Formula::Is(Condition::Child(id)).and(is_bookmark.negate());
        let mut ids = viewer.search(&results)?.unwrap_or_default().results;
        sort(&self.folders, &mut ids);
        Ok(ids)
    }

    /// The shortest way from a home to this tag or query, both included. It's empty if
    /// there is none.
    pub fn path_to(&self, id: Id) -> Vec<Id> {
        let mut found: HashSet<Id> = self.homes.iter().map(|home| home.id).collect();
        let mut paths: VecDeque<_> = self.homes.iter().map(|home| vec![home.id]).collect();
        while let Some(path) = paths.pop_front() {
            let last = path[path.len() - 1];
            if last == id {
                return path;
            }
            for &next in self.inside_tag(last) {
                if found.insert(next) {
                    paths.push_back([&path[..], &[next]].concat());
                }
            }
        }
        vec![]
    }
}

fn sort(folders: &HashMap<Id, Entry>, ids: &mut [Id]) {
    ids.sort_by_cached_key(|id| {
        let object = &folders[id].object;
        let is_query = object.kind() == Kind::Query;
        (is_query, object.title.to_lowercase(), *id)
    });
}
