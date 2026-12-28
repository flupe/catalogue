//! Which tags to show first, when browsing.

use std::collections::{HashMap, HashSet};

use crate::model::Id;

/// Tags from which all the others can be reached: those that aren't in another one,
/// and the first of each cycle that would be missed otherwise.
///
/// Each tagging is a tag, then what it contains. Those that involve something else
/// than `tags` are ignored.
pub fn roots(tags: &[Id], taggings: &[(Id, Id)]) -> HashSet<Id> {
    let known: HashSet<Id> = tags.iter().copied().collect();
    let mut contents: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut inside = HashSet::new();
    for (tag, target) in taggings {
        if known.contains(tag) && known.contains(target) {
            contents.entry(*tag).or_default().push(*target);
            inside.insert(*target);
        }
    }

    // Start with those that nothing else leads to. What still isn't reached after
    // them can only be in a cycle, or inside one.
    let (outside, inside): (Vec<Id>, Vec<Id>) = tags.iter().partition(|tag| !inside.contains(tag));
    let mut roots = HashSet::new();
    let mut reached = HashSet::new();
    for tag in outside.into_iter().chain(inside) {
        if reached.contains(&tag) {
            continue;
        }
        roots.insert(tag);
        let mut to_visit = vec![tag];
        while let Some(id) = to_visit.pop() {
            if reached.insert(id) {
                to_visit.extend(contents.get(&id).into_iter().flatten());
            }
        }
    }
    roots
}
