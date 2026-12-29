//! The hierarchy, beside each page, like the folders of a file browser.
//!
//! It's all in the page, even what is folded, so folding asks nothing to the server.
//! `tree.js` only remembers what was open.

use maud::{Html, html};

use super::{home_title, icon::icon, new_owner};
use crate::{
    model::{Id, Kind, Object},
    store::Entry,
    viewer::Viewer,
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
pub fn tree(viewer: &Viewer, here: &Trail) -> Html {
    let mut nodes = vec![];
    for home in viewer.homes() {
        // Others' homes are only useful if there is something, even only bookmarks.
        if home.object.owner == viewer.person
            || here.ids().first() == Some(&home.id)
            || viewer.inside(home.id).next().is_some()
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
        // What is in a query is elsewhere too, so only show it on the way to the page.
        let is_shown = is_open || entry.object.kind() == Kind::Tag && nodes.len() < MAX_NODES;
        let inside = if is_shown {
            viewer.folders_in(id)
        } else {
            vec![]
        };
        // Tags can contain each other.
        for entry in inside.into_iter().filter(|entry| !path.contains(&entry.id)) {
            let next = nodes.len();
            nodes[position].inside.push(next);
            nodes.push(Node {
                entry,
                path: [&path[..], &[entry.id]].concat(),
                inside: vec![],
            });
        }
        position += 1;
    }

    html! {
        @if homes > 0 {
            ul {
                @for home in &nodes[..homes] { (item(viewer, home, None, &nodes, here)) }
            }
        }
    }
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
            @if is_query { (icon(Kind::Query)) }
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
