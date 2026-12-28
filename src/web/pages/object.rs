//! The page of a bookmark, tag or query.

use maud::{Html, html};

use super::{
    Page, full_name, link, list,
    markdown::markdown,
    owner_color,
    results::{broken, one_page, undecided},
    section,
};
use crate::{
    editor::is_web,
    error::Result,
    formula::{Condition, Formula},
    model::{Content, Id, Kind, Object},
    store::Entry,
    viewer::{Displayed, Viewer},
    web::{
        address, forms,
        place::{Place, Trail},
    },
};

/// On a tag or query, `direct` limits the bookmarks to those directly inside, and
/// `page` is the part of them to show, from 1.
pub fn object(
    viewer: &Viewer,
    entry: &Entry,
    place: &Place,
    direct: bool,
    page: usize,
) -> Result<Page> {
    let object = &entry.object;
    let mut steps = vec![];
    for id in place.via.ids() {
        // Addresses can be shared with someone who can't see all the steps.
        steps.extend(viewer.get(*id)?);
    }
    // Up to this page, included.
    let trail: Trail = steps.iter().map(|step| step.id).chain([entry.id]).collect();
    let place = &Place {
        id: entry.id,
        via: trail.back_to(entry.id),
    };
    let contents = html! {
        (breadcrumb(&steps, &trail, object))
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
            @if object.key().is_some() { " " span.bubble { (full_name(object)) } }
            ", owned by " (object.owner) ", added by ~" (object.creator)
            " on " (object.created)
        }
        (tags(viewer, place, &trail)?)
        @if !object.description.is_empty() {
            div.description { (markdown(&object.description)) }
        }
        @match &object.content {
            Content::Bookmark { url } => (same_address(viewer, entry.id, url.as_str())?),
            Content::Tag { .. } => (inside(viewer, place, &trail, direct, page)?),
            Content::Query { formula, open, .. } => {
                (query(viewer, formula, *open)?)
                (inside(viewer, place, &trail, direct, page)?)
            }
        }
        @if viewer.can_change(object) {
            p { a.button href=(address::object_action(place, "edit")) { "Edit" } }
        }
    };
    Ok(Page::new(&object.title, contents))
}

/// The path that was followed, if there is one.
fn breadcrumb(steps: &[Entry], trail: &Trail, current: &Object) -> Html {
    // Bookmarks have no name, so no color either.
    let color = |object: &Object| object.key().map(|_| owner_color(&object.owner));
    html! {
        @if !steps.is_empty() {
            nav.trail aria-label="Path" {
                ol {
                    @for step in steps {
                        li class=[color(&step.object)] { (link(step, trail.back_to(step.id))) }
                    }
                    li class=[color(current)] aria-current="page" { (current.title) }
                }
            }
        }
    }
}

/// The tags of an object, which can be changed from there.
fn tags(viewer: &Viewer, place: &Place, trail: &Trail) -> Result<Html> {
    let tags = viewer.tags_of(place.id)?;
    Ok(html! {
        div.tags {
            @if !tags.is_empty() { "In:" }
            @for tag in &tags {
                @let place_of_tag = Place { id: tag.id, via: trail.back_to(tag.id) };
                @let link = html! {
                    a href=(address::object(&place_of_tag)) title=(tag.object.title) {
                        (full_name(&tag.object))
                    }
                };
                @if viewer.can_change(&tag.object) {
                    form.bubble action=(address::object_action(place, "untag")) method="post" {
                        (link)
                        button.remove name="tag" value=(tag.id)
                            aria-label=(format!("Remove from {}", tag.object.title)) { "×" }
                    }
                } @else {
                    span.bubble { (link) }
                }
            }
            @if viewer.person.is_user() { (forms::add_tags(place)) }
        }
    })
}

fn same_address(viewer: &Viewer, id: Id, url: &str) -> Result<Html> {
    let others = viewer.same_address(Some(id), url)?;
    Ok(section(
        "Other bookmarks with the same address",
        &Trail::default(),
        &others,
    ))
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

/// What a tag or query contains: the tags and queries directly inside, to walk down,
/// then the bookmarks, by default at any depth.
fn inside(
    viewer: &Viewer,
    place: &Place,
    trail: &Trail,
    direct: bool,
    page: usize,
) -> Result<Html> {
    let child = || Formula::Is(Condition::Child(place.id));
    let under = || Formula::Is(Condition::Under(place.id));
    let is_bookmark = || Formula::Is(Condition::Kind(Kind::Bookmark));
    let (Some(named), Some(direct_bookmarks), Some(all_bookmarks)) = (
        viewer.search(&child().and(is_bookmark().negate()))?,
        viewer.search(&child().and(is_bookmark()))?,
        viewer.search(&under().and(is_bookmark()))?,
    ) else {
        return Ok(broken());
    };

    let (tags, queries): (Vec<_>, Vec<_>) = viewer
        .sorted(&named.results, 0, named.results.len())?
        .into_iter()
        .partition(|entry| entry.object.kind() == Kind::Tag);
    let (direct_count, all_count) = (direct_bookmarks.results.len(), all_bookmarks.results.len());
    let bookmarks = if direct {
        direct_bookmarks
    } else {
        all_bookmarks
    };
    let (shown, links) = one_page(viewer, &bookmarks.results, page, |page| {
        address::bookmarks_page(place, direct, page)
    })?;
    let unsure = [named.undecided, bookmarks.undecided].concat();

    Ok(html! {
        @if named.results.is_empty() && all_count == 0 && unsure.is_empty() {
            p.info { "Nothing here." }
        }
        (section("Tags", trail, &tags))
        (section("Queries", trail, &queries))
        @if all_count > 0 {
            div.heading {
                h2 { "Bookmarks" }
                @if direct_count < all_count {
                    nav aria-label="Which bookmarks" {
                        (choice(&format!("All ({all_count})"), place, false, direct))
                        (choice(&format!("Directly inside ({direct_count})"), place, true, direct))
                    }
                }
            }
            @if shown.is_empty() { p.info { "None directly inside." } } @else { (list(trail, &shown)) }
            (links)
        }
        (undecided(viewer, &unsure, trail)?)
    })
}

/// Shows the bookmarks directly inside, or all of them. It's not a link if it's the
/// current choice.
fn choice(label: &str, place: &Place, direct: bool, current: bool) -> Html {
    html! {
        @if direct == current {
            span aria-current="true" { (label) }
        } @else {
            a href=(address::bookmarks_page(place, direct, 1)) { (label) }
        }
    }
}
