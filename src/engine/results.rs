//! The results of the saved queries, which can depend on each other.

use std::collections::{BTreeMap, HashMap};

use super::{
    Graph, Set, ids,
    view::{Prepared, View},
};
use crate::{
    formula::{Formula, Property},
    model::{Id, Kind, Person},
};

/// What each query finds.
pub type Results = BTreeMap<Id, Set>;

/// A saved query, and the point of view of its owner.
struct Query<'a> {
    id: Id,
    view: &'a View<'a>,
    formula: &'a Formula,
    /// The same, ready to run.
    prepared: Prepared,
}

/// Runs all the queries of a graph, starting from nothing being certain:
///
/// 1. find what is possible, by excluding only what is certain;
/// 2. find what is certain, by excluding all that is possible.
///
/// Each round, more is certain and less is possible, until nothing changes. The
/// difference is then undecided, like the results of `foo := not under:foo`.
///
/// This is the *alternating fixpoint*, for the well-founded semantics. It returns what
/// is certain, then what is possible. The malformed queries are in neither.
pub fn run_queries(graph: &Graph) -> (Results, Results) {
    let saved = ids(&graph.having(&Property::Kind(Kind::Query)));
    let saved = saved.iter().filter_map(|id| {
        let object = &graph.objects[id].object;
        Some((*id, &object.owner, object.formula()?))
    });
    let mut views: HashMap<&Person, View> = HashMap::new();
    for (_, owner, _) in saved.clone() {
        views
            .entry(owner)
            .or_insert_with(|| View::new(graph, owner));
    }
    let queries: Vec<Query> = saved
        .map(|(id, owner, formula)| Query {
            id,
            view: &views[owner],
            formula,
            prepared: views[owner].prepare(formula),
        })
        .collect();

    let mut certain = well_formed(&queries);
    loop {
        let possible = run_until_stable(&queries, &certain);
        let before = std::mem::replace(&mut certain, run_until_stable(&queries, &possible));
        if certain == before || certain == possible {
            return (certain, possible);
        }
    }
}

/// The queries that aren't malformed, without any result yet.
fn well_formed(queries: &[Query]) -> Results {
    let mut remaining: Results = queries.iter().map(|q| (q.id, Set::new())).collect();
    // Those that mention a malformed one are malformed too.
    loop {
        let malformed: Vec<Id> = (queries.iter())
            .filter(|q| remaining.contains_key(&q.id))
            .filter(|q| !q.view.is_well_formed(q.formula, &remaining))
            .map(|q| q.id)
            .collect();
        if malformed.is_empty() {
            return remaining;
        }
        remaining.retain(|id, _| !malformed.contains(id));
    }
}

/// Runs the queries again and again, until there is no new result. What is used inside
/// `not` doesn't change meanwhile, so results are only ever added, and this ends.
fn run_until_stable(queries: &[Query], inside_not: &Results) -> Results {
    let mut results: Results = inside_not.keys().map(|id| (*id, Set::new())).collect();
    loop {
        let mut is_stable = true;
        for query in queries {
            if !results.contains_key(&query.id) {
                continue; // malformed
            }
            let found = query.view.satisfying(&query.prepared, &results, inside_not);
            if results[&query.id] != found {
                results.insert(query.id, found);
                is_stable = false;
            }
        }
        if is_stable {
            return results;
        }
    }
}
