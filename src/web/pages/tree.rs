//! The hierarchy, beside each page, like the folders of a file browser.
//!
//! It's all in the page, even what is folded, so folding asks nothing to the server.
//! `tree.js` only remembers what was open.

use maud::{Html, html};

use super::{home_title, link, owner_color};
use crate::{
    error::Result,
    formula::{Condition, Formula},
    model::{Id, Kind},
    store::Entry,
    viewer::{Hierarchy, Viewer},
    web::place::Trail,
};

/// Something with several parents is there several times, with all that it contains.
/// Past this number, only the path to the current page is complete.
const MAX_NODES: usize = 1000;

/// A tag or query, at one of its places in the tree.
struct Node<'a> {
    entry: &'a Entry,
    /// From the home to this one, included.
    path: Vec<Id>,
    /// Positions of what it contains, in the list of all nodes.
    inside: Vec<usize>,
}

/// `here` is the path to the current page, or to the folder where it is.
pub fn tree(viewer: &Viewer, here: &Trail) -> Result<Html> {
    let hierarchy = Hierarchy::load(viewer)?;
    let mut nodes = vec![];
    for home in &hierarchy.homes {
        // Others' homes are only useful if there is something, even only bookmarks.
        if home.object.owner == viewer.person
            || here.ids().first() == Some(&home.id)
            || !hierarchy.inside_tag(home.id).is_empty()
            || has_something(viewer, home.id)?
        {
            nodes.push(Node {
                entry: home,
                path: vec![home.id],
                inside: vec![],
            });
        }
    }
    let homes = nodes.len();

    // Level by level, so that the deepest are missing if there are too many.
    let mut position = 0;
    while position < nodes.len() {
        let Node { entry, path, .. } = &nodes[position];
        let (id, path) = (entry.id, path.clone());
        let is_open = here.ids().starts_with(&path);
        let inside = match entry.object.kind() {
            // Running them all would be slow.
            Kind::Query if is_open => hierarchy.inside_query(viewer, id)?,
            Kind::Tag if is_open || nodes.len() < MAX_NODES => hierarchy.inside_tag(id).to_vec(),
            _ => vec![],
        };
        // Tags can contain each other.
        for id in inside.into_iter().filter(|id| !path.contains(id)) {
            let next = nodes.len();
            nodes[position].inside.push(next);
            nodes.push(Node {
                entry: &hierarchy.folders[&id],
                path: [&path[..], &[id]].concat(),
                inside: vec![],
            });
        }
        position += 1;
    }

    Ok(html! {
        @if homes > 0 {
            ul {
                @for home in &nodes[..homes] { (item(viewer, home, home, &nodes, here)) }
            }
        }
    })
}

fn has_something(viewer: &Viewer, home: Id) -> Result<bool> {
    let answer = viewer.search(&Formula::Is(Condition::Child(home)))?;
    Ok(!answer.unwrap_or_default().results.is_empty())
}

/// A node and all that it contains.
fn item(viewer: &Viewer, node: &Node, home: &Node, nodes: &[Node], here: &Trail) -> Html {
    let object = &node.entry.object;
    let is_home = node.path.len() == 1;
    // The home already tells who owns what is inside, except for these.
    let color =
        (is_home || object.owner != home.entry.object.owner).then(|| owner_color(&object.owner));
    let title = html! {
        span class=[color] title=[(object.kind() == Kind::Query).then_some("Query")]
            aria-current=[(here.ids() == node.path).then_some("location")] {
            @if is_home {
                a href=(super::address::object(&node.entry.id.into())) {
                    (home_title(viewer, node.entry))
                }
            } @else {
                (link(node.entry, node.path[..node.path.len() - 1].iter().copied().collect()))
            }
        }
    };
    let is_on_path = here.ids().starts_with(&node.path);
    let path: Trail = node.path.iter().copied().collect();
    html! {
        li {
            @if node.inside.is_empty() {
                div { (title) }
            } @else {
                details data-path=(path) data-on-path[is_on_path] open[is_home || is_on_path] {
                    summary { (title) }
                    ul {
                        @for &position in &node.inside {
                            (item(viewer, &nodes[position], home, nodes, here))
                        }
                    }
                }
            }
        }
    }
}
