//! Descriptions are written in Markdown, and converted each time they are shown.

use std::sync::Arc;

use comrak::{
    Arena, Options, ResolvedReference, format_html, nodes::NodeValue, options::BrokenLinkReference,
    parse_document,
};
use maud::Html;

use super::formula::mention;
use crate::{
    model::{Name, Person},
    viewer::Viewer,
    web::address,
};

/// Safe with any text: comrak drops links like `javascript:`, and HTML is shown as it
/// was typed.
///
/// Tags and queries can be mentioned, like `[~lucas/movies]`, or be the address of a link,
/// like `[these](movies)`. Without an owner, it's the one of the description, so that the
/// link is the same for every reader.
pub fn markdown(viewer: &Viewer, owner: &Person, text: &str) -> Html {
    let mut options = Options::default();
    options.render.escape = true;
    options.render.hardbreaks = true; // line breaks stay where they were typed
    options.extension.autolink = true;
    options.extension.strikethrough = true;
    options.extension.table = true;
    // Makes a link of [~lucas/movies], but not of [sic].
    options.parse.broken_link_callback = Some(Arc::new(|link: BrokenLinkReference| {
        let name: Name = link.original.parse().ok()?;
        name.owner?;
        Some(ResolvedReference::new(link.original, ""))
    }));

    let arena = Arena::new();
    let root = parse_document(&arena, text, &options);
    // Collected first, because the links are replaced meanwhile.
    for node in root.descendants().collect::<Vec<_>>() {
        let NodeValue::Link(link) = node.data.borrow().value.clone() else {
            continue;
        };
        let Ok(mut name) = link.url.parse::<Name>() else {
            continue;
        };
        let text = node.first_child().map(|it| it.data.borrow().value.clone());
        let is_mention =
            name.owner.is_some() && text == Some(NodeValue::Text(link.url.clone().into()));
        name.owner.get_or_insert_with(|| owner.clone());

        let replacement = match viewer.find(&name) {
            id if is_mention => {
                let bubble = mention(viewer, id).into_string();
                vec![&*arena.alloc(NodeValue::Raw(bubble).into())]
            }
            Some(id) => {
                if let NodeValue::Link(link) = &mut node.data.borrow_mut().value {
                    link.url = address::object(&id.into());
                }
                continue;
            }
            // Only the text stays. It can't say if the tag exists but can't be read.
            None => node.children().collect(),
        };
        for new in replacement {
            node.insert_before(new);
        }
        node.detach();
    }

    let mut html = String::new();
    format_html(root, &options, &mut html).expect("a string accepts everything");
    Html::from_already_escaped(html)
}
