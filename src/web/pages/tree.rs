//! The hierarchy, beside each page, like the folders of a file browser.
//!
//! It's all in the page, even what is folded, so folding asks nothing to the server.
//! `tree.js` only remembers what was open.

use maud::{Html, html};

use super::{home_title, new_owner};
use crate::{
    error::Result,
    formula::{Condition, Formula},
    model::{Id, Kind, Object},
    store::Entry,
    viewer::{Hierarchy, Viewer},
    web::{
        address,
        place::{Place, Trail},
    },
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
                @for home in &nodes[..homes] { (item(viewer, home, None, &nodes, here)) }
            }
        }
    })
}

fn has_something(viewer: &Viewer, home: Id) -> Result<bool> {
    let answer = viewer.search(&Formula::Is(Condition::Child(home)))?;
    Ok(!answer.unwrap_or_default().results.is_empty())
}

/// A node and all that it contains.
fn item(
    viewer: &Viewer,
    node: &Node,
    parent: Option<&Object>,
    nodes: &[Node],
    here: &Trail,
) -> Html {
    let object = &node.entry.object;
    let is_home = parent.is_none();
    let is_query = object.kind() == Kind::Query;
    let place = Place {
        id: node.entry.id,
        via: node.path[..node.path.len() - 1].iter().copied().collect(),
    };
    let title = if is_home {
        home_title(viewer, node.entry)
    } else {
        &object.title
    };
    // The name can be cut if it's too long, so it's also in the tooltip.
    let tooltip = format!("{title}{}", if is_query { " (query)" } else { "" });
    let title = html! {
        a class=[new_owner(object, parent)] href=(address::object(&place)) title=(tooltip)
            aria-current=[(here.ids() == node.path).then_some("location")] {
            span { (title) }
            @if is_query { (wand()) }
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
                            (item(viewer, &nodes[position], Some(object), nodes, here))
                        }
                    }
                }
            }
        }
    }
}

/// A magic wand, for queries.
fn wand() -> Html {
    html! {
        svg.wand viewBox="0 0 16 16" aria-hidden="true" {
            path d="M2 14 9.5 6.5M12 1.5v5M9.5 4h5M5.5 1.5v3M4 3h3M13 9.5v3M11.5 11h3" {}
        }
    }
}
