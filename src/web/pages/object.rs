//! The page of a bookmark, tag or query.

use maud::{Html, html};

use super::{
    Page, link,
    markdown::markdown,
    results::{broken, results},
    section,
};
use crate::{
    editor::is_web,
    engine::Answer,
    error::Result,
    formula::{Condition, Formula},
    model::{Content, Id},
    store::Entry,
    viewer::{Displayed, Viewer},
    web::{address, forms},
};

/// `page` is the part of its contents to show, from 1.
pub fn object(viewer: &Viewer, entry: &Entry, page: usize) -> Result<Page> {
    let object = &entry.object;
    let contents = html! {
        @if let Content::Bookmark { url } = &object.content {
            p.address {
                @if is_web(url.as_str()) {
                    a href=(url) rel="noreferrer" { (url) }
                } @else {
                    (url)
                }
            }
        }
        h1 { (object.title) }
        p.info {
            (object.kind())
            @if let Some(name) = object.full_name() { " " (name) }
            ", owned by " (object.owner) ", added by ~" (object.creator)
            " on " (object.created)
        }
        (tags(viewer, entry.id)?)
        @if !object.description.is_empty() {
            div.description { (markdown(&object.description)) }
        }
        @match &object.content {
            Content::Bookmark { url } => (same_address(viewer, entry.id, url.as_str())?),
            Content::Tag { .. } => (inside(viewer, entry, page)?),
            Content::Query { formula, open, .. } => {
                (query(viewer, formula, *open)?)
                (inside(viewer, entry, page)?)
            }
        }
        @if viewer.can_change(object) {
            p { a.button href=(address::object_action(entry.id, "edit")) { "Edit" } }
        }
    };
    Ok(Page::new(&object.title, contents))
}

/// The tags of an object, which can be changed from there.
fn tags(viewer: &Viewer, id: Id) -> Result<Html> {
    let tags = viewer.tags_of(id)?;
    Ok(html! {
        div.tags {
            @if !tags.is_empty() { "In:" }
            @for tag in &tags {
                @if viewer.can_change(&tag.object) {
                    form.bubble action=(address::object_action(id, "untag")) method="post" {
                        (link(tag))
                        button.remove name="tag" value=(tag.id)
                            aria-label=(format!("Remove from {}", tag.object.title)) { "×" }
                    }
                } @else {
                    span.bubble { (link(tag)) }
                }
            }
            @if viewer.person.is_user() { (forms::add_tags(id)) }
        }
    })
}

fn same_address(viewer: &Viewer, id: Id, url: &str) -> Result<Html> {
    let others = viewer.same_address(Some(id), url)?;
    Ok(section("Other bookmarks with the same address", &others))
}

fn query(viewer: &Viewer, formula: &Formula, open: bool) -> Result<Html> {
    let Displayed { text, is_complete } = viewer.display(formula)?;
    Ok(html! {
        @if is_complete {
            p { code { (text) } " " a href=(address::search(&text)) { "Search" } }
        } @else {
            p.info { "Its formula mentions things that you can't see." }
        }
        @if open {
            p.info { "Open: its results also belong to its tags." }
        }
    })
}

/// What a tag or query contains.
fn inside(viewer: &Viewer, entry: &Entry, page: usize) -> Result<Html> {
    let Some(children) = viewer.search(&Formula::Is(Condition::Child(entry.id)))? else {
        return Ok(broken());
    };
    let under = viewer
        .search(&Formula::Is(Condition::Under(entry.id)))?
        .unwrap_or_default();
    let name = entry.object.full_name().unwrap_or_default();
    Ok(html! {
        @if children == Answer::default() { p.info { "Nothing here." } }
        @if under.results.len() > children.results.len() {
            p {
                a href=(address::search(&format!("under:{name}"))) {
                    "Everything under it (" (under.results.len()) ")"
                }
            }
        }
        (results(viewer, &children, page, |page| address::object_page(entry.id, page))?)
    })
}
