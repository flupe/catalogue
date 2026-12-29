//! Reads the graph from the database.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rusqlite::{Result, Transaction};

use super::{
    Graph, Node, Set,
    results::{Results, run_queries},
};
use crate::{
    model::{Id, Person},
    store,
};

impl Graph {
    /// Reads all that is needed, and runs the saved queries.
    pub fn load(db: &Transaction, today: Date) -> Result<Self> {
        let opened = db
            .prepare_cached(
                "SELECT id FROM object WHERE trashed IS NULL AND (kind = 'tag' OR open)",
            )?
            .query_map([], |row| Ok(row.get::<_, Id>(0)? as u64))?
            .collect::<Result<_>>()?;
        let mut nodes: BTreeMap<Id, Node> = db
            .prepare_cached("SELECT * FROM object WHERE trashed IS NULL")?
            .query_map([], |row| {
                let node = Node {
                    kind: row.get("kind")?,
                    url: row.get("url")?,
                    formula: row.get("formula")?,
                    creator: row.get("creator")?,
                    created: store::read_date(row, "created")?,
                    owner: row.get("owner")?,
                    readers: vec![],
                };
                Ok((row.get("id")?, node))
            })?
            .collect::<Result<_>>()?;
        for reader in db
            .prepare_cached("SELECT object, person FROM reader")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        {
            let (object, person): (Id, Person) = reader?;
            if let Some(node) = nodes.get_mut(&object) {
                node.readers.push(person);
            }
        }
        let mut tagged: HashMap<Id, Set> = HashMap::new();
        for tagging in db
            .prepare_cached("SELECT tag, target FROM tagging")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        {
            let (tag, target): (Id, Id) = tagging?;
            tagged.entry(tag).or_default().insert(target as u64);
        }
        let mut groups: HashMap<String, Vec<Person>> = HashMap::new();
        for membership in db
            .prepare_cached("SELECT user, person FROM membership")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        {
            let (user, group) = membership?;
            groups.entry(user).or_default().push(group);
        }

        let mut graph = Self {
            today,
            nodes,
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
