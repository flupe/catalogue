//! The page of a bookmark, tag or query.

use std::iter;

use maud::{Html, html};

use super::{
    Page, creator,
    formula::formula as pretty,
    full_name,
    icon::icon,
    link, list,
    markdown::markdown,
    new_owner, person,
    results::{broken, one_page, undecided},
    section,
};
use crate::{
    editor::is_web,
    error::Result,
    formula::{Condition, Formula},
    model::{Content, Id, Kind, Object, Person},
    store::Entry,
    viewer::{Displayed, Inclusions, Inherited, Viewer},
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
    let Inclusions {
        tags,
        inherited,
        queries,
    } = viewer.inclusions(place.id)?;
    let contents = html! {
        div.object {
            div {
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
                h1.with-icon { (icon(object.kind())) span { (object.title) } }
                (tagged_with(viewer, place, &trail, &tags)?)
            }
            (details(viewer, object, &trail, &inherited, &queries)?)
            div {
                (description(object))
                @match &object.content {
                    Content::Bookmark { .. } => {}
                    Content::Tag { .. } => (inside(viewer, place, &trail, direct, page)?),
                    Content::Query { formula, open, .. } => {
                        (query(viewer, formula, *open)?)
                        (inside(viewer, place, &trail, direct, page)?)
                    }
                }
                @if viewer.can_change(object) {
                    p { a.button href=(address::object_action(place, "edit")) { "Edit" } }
                }
                @if let Content::Bookmark { url } = &object.content {
                    (versions(viewer, entry.id, url.as_str())?)
                }
            }
        }
    };
    // Bookmarks aren't in the tree, but the tag or query before them is.
    let folders = match object.kind() {
        Kind::Bookmark => place.via.clone(),
        Kind::Tag | Kind::Query => trail,
    };
    Ok(Page::new(&object.title, contents).at(folders))
}

/// What an object is, where it comes from, the tags that it inherits and the queries
/// that it matches. This is in the right column, if there is room.
fn details(
    viewer: &Viewer,
    object: &Object,
    trail: &Trail,
    inherited: &[Inherited],
    queries: &[Entry],
) -> Result<Html> {
    let inherited = (inherited.iter())
        // They contain almost everything.
        .filter(|inherited| !inherited.tag.object.is_home())
        .map(|Inherited { tag, through }| {
            let name = html! { span.bubble { (full_name(viewer, &tag.object)?) } };
            Ok(contained_in(
                tag,
                trail,
                &format!("through {through}"),
                name,
            ))
        });
    let queries = queries.iter().map(|query| {
        let name = html! { span.bubble { (full_name(viewer, &query.object)?) } };
        Ok(contained_in(query, trail, "", name))
    });
    Ok(html! {
        dl.details {
            div { dt { "Kind" } dd { (object.kind()) } }
            @if object.key().is_some() {
                div { dt { "Name" } dd { span.bubble { (full_name(viewer, object)?) } } }
            }
            div { dt { "Owner" } dd { (person(viewer, &object.owner)?) } }
            div { dt { "Added by" } dd { (creator(viewer, object)?) } }
            div { dt { "Added on" } dd { (object.created) } }
            // As in the form, which only they can open.
            @if viewer.can_change(object) {
                div { dt { "Visible to" } dd { (readers(viewer, object)?) } }
            }
            (first_ones("Also in", inherited.collect::<Result<_>>()?))
            (first_ones("Matches", queries.collect::<Result<_>>()?))
        }
    })
}

/// Everyone who can read an object, in words.
fn readers(viewer: &Viewer, object: &Object) -> Result<Html> {
    let includes = |person| object.owner == person || object.readers.contains(&person);
    Ok(html! {
        @if includes(Person::Public) {
            "everyone"
        } @else if includes(Person::SignedUsers) {
            "everyone signed in"
        } @else if object.readers.is_empty() {
            "only its owner"
        } @else {
            "its owner"
            @for reader in &object.readers { ", " (person(viewer, reader)?) }
        }
    })
}

/// The same in one sentence, for the other versions of a bookmark.
fn origin(viewer: &Viewer, object: &Object) -> Result<Html> {
    Ok(html! {
        p.info {
            (object.kind())
            @if object.key().is_some() { " " span.bubble { (full_name(viewer, object)?) } }
            ", owned by " (person(viewer, &object.owner)?)
            ", added by " (creator(viewer, object)?) " on " (object.created)
        }
    })
}

fn description(object: &Object) -> Html {
    html! {
        @if !object.description.is_empty() {
            div.description { (markdown(&object.description)) }
        }
    }
}

/// The path that was followed, if there is one.
fn breadcrumb(steps: &[Entry], trail: &Trail, current: &Object) -> Html {
    let objects = || steps.iter().map(|step| &step.object).chain([current]);
    let parents = iter::once(None).chain(objects().map(Some));
    let mut colors = (objects().zip(parents)).map(|(object, parent)| new_owner(object, parent));
    html! {
        @if !steps.is_empty() {
            nav.trail aria-label="Path" {
                ol {
                    @for (step, color) in steps.iter().zip(&mut colors) {
                        li class=[color] { (link(step, trail.back_to(step.id))) }
                    }
                    li class=[colors.next().flatten()] aria-current="page" { (current.title) }
                }
            }
        }
    }
}

/// The tags of an object, which can be changed from there.
fn tagged_with(viewer: &Viewer, place: &Place, trail: &Trail, tags: &[Entry]) -> Result<Html> {
    Ok(html! {
        @if !tags.is_empty() || viewer.person.is_user() {
            div.tags {
                "Tagged with:"
                @for tag in tags {
                    (contained_in(tag, trail, "", html! {
                        @if viewer.can_change(&tag.object) {
                            form.bubble action=(address::object_action(place, "untag")) method="post" {
                                (full_name(viewer, &tag.object)?)
                                button.remove name="tag" value=(tag.id)
                                    aria-label=(format!("Remove from {}", tag.object.title)) { "×" }
                            }
                        } @else {
                            span.bubble { (full_name(viewer, &tag.object)?) }
                        }
                    }))
                }
                @if viewer.person.is_user() { (forms::add_tags(place)) }
            }
        }
    })
}

/// Something that contains the object: its title, then its name.
fn contained_in(entry: &Entry, trail: &Trail, explanation: &str, name: Html) -> Html {
    let explanation = Some(explanation).filter(|text| !text.is_empty());
    html! {
        div.tagged title=[explanation] { (link(entry, trail.back_to(entry.id))) (name) }
    }
}

/// How many inherited tags, and queries, are visible at first.
const FIRST_ONES: usize = 10;

/// A list among the details, that can be unfolded if it's long, or nothing if it's
/// empty.
fn first_ones(label: &str, items: Vec<Html>) -> Html {
    let (first, others) = items.split_at(items.len().min(FIRST_ONES));
    html! {
        @if !first.is_empty() {
            div.containers {
                dt { (label) }
                dd {
                    @for item in first { (item) }
                    @if !others.is_empty() {
                        details {
                            summary { "and " (others.len()) " more" }
                            @for item in others { (item) }
                        }
                    }
                }
            }
        }
    }
}

/// The other bookmarks with the same address: each has its own title, tags and
/// description.
fn versions(viewer: &Viewer, id: Id, url: &str) -> Result<Html> {
    let others = viewer.same_address(Some(id), url)?;
    let mut versions = vec![];
    for entry in &others {
        versions.push((entry, viewer.tags_of(entry.id)?));
    }
    // The path to this bookmark doesn't lead to the others.
    let trail = &Trail::default();
    Ok(html! {
        @if !versions.is_empty() {
            section #versions {
                h2 { "Other versions (" (versions.len()) ")" }
                p.help { "Bookmarks with the same address." }
                @for (entry, tags) in versions {
                    article {
                        h3 { (link(entry, trail.clone())) }
                        (origin(viewer, &entry.object)?)
                        @if !tags.is_empty() {
                            div.tags {
                                "Tagged with:"
                                @for tag in &tags {
                                    (contained_in(tag, trail, "", html! {
                                        span.bubble { (full_name(viewer, &tag.object)?) }
                                    }))
                                }
                            }
                        }
                        (description(&entry.object))
                    }
                }
            }
        }
    })
}

fn query(viewer: &Viewer, formula: &Formula, open: bool) -> Result<Html> {
    let Displayed { text, is_complete } = viewer.display(formula)?;
    Ok(html! {
        @if is_complete {
            div.query-formula {
                span { "Formula:" }
                (pretty(viewer, formula)?)
                @if viewer.person.is_user() { a href=(address::search(&text)) { "Search" } }
            }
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
        (section(viewer, "Tags", trail, &tags)?)
        (section(viewer, "Queries", trail, &queries)?)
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
            @if shown.is_empty() { p.info { "None directly inside." } } @else { (list(viewer, trail, &shown)?) }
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
