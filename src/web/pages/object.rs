//! The page of a bookmark, tag or query.

use std::iter;

use maud::{Html, html};
use url::Url;

use super::{
    Page, creator,
    formula::formula as pretty,
    full_name,
    icon::{icon, trash_can},
    link, list,
    markdown::markdown,
    new_owner, person,
    results::{broken, one_page, undecided},
    section,
};
use crate::{
    editor::is_web,
    error::Result,
    formula::{Condition, Formula, Property},
    model::{Content, Id, Kind, Object, Person},
    store::Entry,
    viewer::{Displayed, Inclusions, Inherited, Viewer},
    web::{
        address, forms,
        place::{Place, Trail},
    },
};

/// On a tag, `direct` limits the bookmarks to those directly inside. `page` is the part
/// of the bookmarks to show, from 1.
pub fn object(
    viewer: &Viewer,
    entry: &Entry,
    place: &Place,
    direct: bool,
    page: usize,
) -> Result<Page> {
    let object = &entry.object;
    // Addresses can be shared with someone who can't see all the steps. A path with a hole
    // would be misleading, so there is none for them. The same goes for a path that
    // doesn't exist any more: see `place.rs`.
    let steps: Option<Vec<_>> = place.via.ids().iter().map(|id| viewer.get(*id)).collect();
    let is_path = viewer.is_path(&[place.via.ids(), &[entry.id]].concat());
    let steps = steps.filter(|_| is_path).unwrap_or_default();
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
    } = viewer.inclusions(place.id);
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
        h1.with-icon {
            (icon(object.kind()))
            span {
                (object.title)
                @if object.key().is_some() { " " span.bubble { (full_name(viewer, object)) } }
            }
        }
        p.origin {
            (origin(viewer, object))
            // As in the form, which only they can open.
            @if viewer.can_change(object) { ", visible to " (readers(viewer, object)) }
        }
        @if viewer.can_change(object) { (buttons(place, object)) }
        dl.properties {
            (tagged_with(viewer, place, &trail, &tags))
            @if let Content::Query { formula, open, .. } = &object.content {
                (query(viewer, formula, *open))
            }
        }
        (also_in(viewer, &trail, &inherited))
        (matches(viewer, &trail, &queries))
        (description(viewer, entry)?)
        @match object.kind() {
            Kind::Bookmark => {}
            kind => (inside(viewer, kind, place, &trail, direct, page)),
        }
        @if let Content::Bookmark { url } = &object.content {
            (versions(viewer, entry.id, url)?)
        }
    };
    // Bookmarks aren't in the tree, but the tag or query before them is.
    let folders = match object.kind() {
        Kind::Bookmark => place.via.clone(),
        Kind::Tag | Kind::Query => trail,
    };
    // Only the owners of a tag can put something in it.
    let add_to = match object.kind() {
        Kind::Tag if viewer.can_change(object) => viewer.shortest_name(entry),
        _ => None,
    };
    let page = Page::new(&object.title, contents).at(folders);
    Ok(page.adding_to(add_to.unwrap_or_default()))
}

/// Who an object belongs to, and where it comes from.
fn origin(viewer: &Viewer, object: &Object) -> Html {
    html! {
        "Owned by " (person(viewer, &object.owner))
        ", added by " (creator(viewer, object)) " on " (object.created)
    }
}

/// What its owners can do with an object.
fn buttons(place: &Place, object: &Object) -> Html {
    html! {
        div.buttons {
            a.button href=(address::object_action(place, "edit")) { "Edit" }
            // A home can't be deleted.
            @if !object.is_home() {
                form action=(address::object_action(place, "delete")) method="post" {
                    button title="Move to the trash, where it can be restored" {
                        (trash_can()) " Trash"
                    }
                }
            }
        }
    }
}

/// Everyone who can read an object, in words.
fn readers(viewer: &Viewer, object: &Object) -> Html {
    let includes = |person| object.owner == person || object.readers.contains(&person);
    html! {
        @if includes(Person::Public) {
            "everyone"
        } @else if includes(Person::SignedUsers) {
            "everyone signed in"
        } @else if object.readers.is_empty() {
            "only its owner"
        } @else {
            "its owner"
            @for reader in &object.readers { ", " (person(viewer, reader)) }
        }
    }
}

fn description(viewer: &Viewer, entry: &Entry) -> Result<Html> {
    let description = viewer.description(entry)?;
    Ok(html! {
        @if !description.is_empty() { div.description { (markdown(viewer, &entry.object.owner, &description)) } }
    })
}

/// The path that was followed, if there is one.
fn breadcrumb(steps: &[&Entry], trail: &Trail, current: &Object) -> Html {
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
fn tagged_with(viewer: &Viewer, place: &Place, trail: &Trail, tags: &[&Entry]) -> Html {
    html! {
        @if !tags.is_empty() {
            dt { "Tagged with:" }
            dd.tags {
                @for tag in tags {
                    (contained_in(tag, trail, "", html! {
                        span.bubble { (full_name(viewer, &tag.object)) }
                        @if viewer.can_change(&tag.object) {
                            form action=(address::object_action(place, "untag")) method="post" {
                                button.remove name="tag" value=(tag.id) title="Remove tag"
                                    aria-label=(format!("Remove from {}", tag.object.title)) { "×" }
                            }
                        }
                    }))
                }
            }
        }
        @if viewer.person.is_user() {
            // A value always needs a label.
            @if tags.is_empty() { dt.unseen { "Tagged with:" } }
            dd.new-tags { (forms::add_tags(place)) }
        }
    }
}

/// The tags that an object inherits.
fn also_in(viewer: &Viewer, trail: &Trail, inherited: &[Inherited]) -> Html {
    let tags = (inherited.iter())
        // They contain almost everything.
        .filter(|inherited| !inherited.tag.object.is_home())
        .map(|Inherited { tag, through }| {
            let name = html! { span.bubble { (full_name(viewer, &tag.object)) } };
            contained_in(tag, trail, &format!("through {through}"), name)
        });
    folded("Also in", tags.collect())
}

/// The queries that an object matches.
fn matches(viewer: &Viewer, trail: &Trail, queries: &[&Entry]) -> Html {
    let queries = queries.iter().map(|query| {
        let name = html! { span.bubble { (full_name(viewer, &query.object)) } };
        contained_in(query, trail, "", name)
    });
    folded("Matches", queries.collect())
}

/// Something that contains the object: its title, then its name.
fn contained_in(entry: &Entry, trail: &Trail, explanation: &str, name: Html) -> Html {
    let explanation = Some(explanation).filter(|text| !text.is_empty());
    html! {
        div.tagged title=[explanation] { (link(entry, trail.back_to(entry.id))) (name) }
    }
}

/// A list to unfold, or nothing if it's empty.
fn folded(label: &str, items: Vec<Html>) -> Html {
    html! {
        @if !items.is_empty() {
            details.folded {
                summary { (label) " (" (items.len()) ")" }
                div.tags { @for item in items { (item) } }
            }
        }
    }
}

/// The other bookmarks with the same address: each has its own title, tags and
/// description.
fn versions(viewer: &Viewer, id: Id, url: &Url) -> Result<Html> {
    let mut versions = viewer.at_address(url);
    versions.retain(|entry| entry.id != id);
    // The path to this bookmark doesn't lead to the others.
    let trail = &Trail::default();
    Ok(html! {
        @if !versions.is_empty() {
            section #versions {
                h2 { "Other versions (" (versions.len()) ")" }
                p.help { "Bookmarks with the same address." }
                @for entry in versions {
                    @let tags = viewer.tags_of(entry.id);
                    article {
                        h3 { (link(entry, trail.clone())) }
                        p.info { (origin(viewer, &entry.object)) }
                        @if !tags.is_empty() {
                            div.tags {
                                span { "Tagged with:" }
                                @for tag in &tags {
                                    (contained_in(tag, trail, "", html! {
                                        span.bubble { (full_name(viewer, &tag.object)) }
                                    }))
                                }
                            }
                        }
                        (description(viewer, entry)?)
                    }
                }
            }
        }
    })
}

fn query(viewer: &Viewer, formula: &Formula, open: bool) -> Html {
    let Displayed { text, is_complete } = viewer.display(formula);
    html! {
        dt.formula-label { "Formula:" }
        dd {
            @if is_complete {
                div.with-link {
                    (pretty(viewer, formula))
                    @if viewer.person.is_user() { a href=(address::search(&text)) { "Search" } }
                }
            } @else {
                p.info { "It mentions things that you can't see." }
            }
            @if open {
                p.info { "Open: its results also belong to its tags." }
            }
        }
    }
}

/// What a tag contains: the tags and queries directly inside, to walk down, then the
/// bookmarks, by default at any depth. For a query, only its results.
fn inside(
    viewer: &Viewer,
    kind: Kind,
    place: &Place,
    trail: &Trail,
    direct: bool,
    page: usize,
) -> Html {
    let child = || Formula::Is(Condition::Child(place.id));
    let under = || Formula::Is(Condition::Under(place.id));
    let all = if kind == Kind::Query {
        child()
    } else {
        under()
    };
    let is_bookmark = || Formula::Is(Condition::Has(Property::Kind(Kind::Bookmark)));
    let (Some(named), Some(direct_bookmarks), Some(all_bookmarks)) = (
        viewer.search(&child().and(is_bookmark().negate())),
        viewer.search(&child().and(is_bookmark())),
        viewer.search(&all.and(is_bookmark())),
    ) else {
        return broken();
    };

    let (tags, queries): (Vec<_>, Vec<_>) = viewer
        .sorted(&named.results, 0, named.results.len())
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
    });
    let unsure = [named.undecided, bookmarks.undecided].concat();

    html! {
        (section(viewer, "Tags", tags.len(), trail, tags))
        (section(viewer, "Queries", queries.len(), trail, queries))
        div.heading {
            h2 { "Bookmarks (" (bookmarks.results.len()) ")" }
            @if direct_count < all_count {
                nav aria-label="Which bookmarks" {
                    (choice(&format!("All ({all_count})"), place, false, direct))
                    (choice(&format!("Directly inside ({direct_count})"), place, true, direct))
                }
            }
        }
        (list(viewer, trail, shown))
        (links)
        (undecided(viewer, &unsure, trail))
    }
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
