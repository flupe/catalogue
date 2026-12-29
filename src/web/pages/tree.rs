//! The hierarchy, beside each page, like the folders of a file browser.
//!
//! It's all in the page, even what is folded, so folding asks nothing to the server.
//! `tree.js` only remembers what was open.

use maud::{Html, html};

use super::{icon::icon, new_owner};
use crate::{
    error::Result,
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
    /// From the first level to this one, included.
    path: Vec<Id>,
    /// Positions of what it contains, in the list of all nodes.
    inside: Vec<usize>,
}

/// `here` is the path to the current page, or to the folder where it is.
pub fn tree(viewer: &Viewer, here: &Trail) -> Result<Html> {
    let chosen = viewer.sidebar_tag()?;
    let roots = match chosen {
        Some(tag) => viewer.folders_in(tag.id),
        // Even the empty ones: they can have a description.
        None => viewer.homes(),
    };
    let roots = roots.into_iter().map(|entry| Node {
        entry,
        path: vec![entry.id],
        inside: vec![],
    });
    let mut nodes: Vec<_> = roots.collect();
    let roots = nodes.len();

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

    Ok(html! {
        @if roots > 0 {
            ul {
                @for root in &nodes[..roots] { (item(root, chosen.map(|tag| &tag.object), &nodes, here)) }
            }
        }
    })
}

/// A node and all that it contains. `parent` is where it is, even if it isn't shown.
fn item(node: &Node, parent: Option<&Object>, nodes: &[Node], here: &Trail) -> Html {
    let object = &node.entry.object;
    let is_root = node.path.len() == 1;
    let is_home = is_root && object.is_home();
    // Homes always have the color of their owner.
    let parent = parent.filter(|_| !is_home);
    let is_query = object.kind() == Kind::Query;
    let place = Place {
        id: node.entry.id,
        via: node.path[..node.path.len() - 1].iter().copied().collect(),
    };
    let title = &object.title;
    // The name can be cut if it's too long, so it's also in the tooltip.
    let tooltip = format!("{title}{}", if is_query { " (query)" } else { "" });
    let link = html! {
        a class=[new_owner(object, parent)] href=(address::object(&place)) title=(tooltip)
            aria-current=[(here.ids() == node.path).then_some("location")] {
            span { (title) }
            @if is_query { (icon(Kind::Query)) }
        }
    };
    let is_on_path = here.ids().starts_with(&node.path);
    let path: Trail = node.path.iter().copied().collect();
    html! {
        li.home[is_home] {
            div { (link) }
            // Beside the link and not around it: some screen readers don't see a link inside
            // a button.
            @if !node.inside.is_empty() {
                details data-path=(path) data-on-path[is_on_path] open[is_root || is_on_path] {
                    summary aria-label={ "Inside " (title) } {}
                    ul {
                        @for &position in &node.inside {
                            (item(&nodes[position], Some(object), nodes, here))
                        }
                    }
                }
            }
        }
    }
}
