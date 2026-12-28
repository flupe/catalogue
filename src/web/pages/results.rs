//! The results of a search, or of a query.

use maud::{Html, html};

use super::section;
use crate::{
    engine::Answer,
    error::Result,
    model::{Id, Kind},
    store::Entry,
    viewer::Viewer,
    web::place::Trail,
};

const PAGE_SIZE: usize = 50;
const MAX_UNDECIDED: usize = 20;

/// Instead of the results, when a formula is malformed.
pub fn broken() -> Html {
    html! {
        p.warning {
            "This is broken: it mentions something that doesn't exist, that its owner \
             can't read, or another broken query."
        }
    }
}

/// The results of a search: one page of them, then what is undecided. `address` is the
/// one of each page.
pub fn results(
    viewer: &Viewer,
    answer: &Answer,
    page: usize,
    address: impl Fn(usize) -> String,
) -> Result<Html> {
    let (shown, links) = one_page(viewer, &answer.results, page, address)?;
    let trail = Trail::default();
    let of_kind = |kind| {
        shown
            .iter()
            .filter(move |entry| entry.object.kind() == kind)
    };
    Ok(html! {
        (section(viewer, "Tags", &trail, of_kind(Kind::Tag))?)
        (section(viewer, "Queries", &trail, of_kind(Kind::Query))?)
        (section(viewer, "Bookmarks", &trail, of_kind(Kind::Bookmark))?)
        (links)
        (undecided(viewer, &answer.undecided, &trail)?)
    })
}

/// Part of a long list, and the links to the other parts.
pub fn one_page(
    viewer: &Viewer,
    ids: &[Id],
    page: usize,
    address: impl Fn(usize) -> String,
) -> Result<(Vec<Entry>, Html)> {
    let pages = ids.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let shown = viewer.sorted(ids, (page - 1) * PAGE_SIZE, PAGE_SIZE)?;
    let links = html! {
        @if pages > 1 {
            nav.pages {
                @if page > 1 { a href=(address(page - 1)) { "Previous" } }
                "Page " (page) " of " (pages)
                @if page < pages { a href=(address(page + 1)) { "Next" } }
            }
        }
    };
    Ok((shown, links))
}

/// `trail` is as in [`section`].
pub fn undecided(viewer: &Viewer, ids: &[Id], trail: &Trail) -> Result<Html> {
    let shown = viewer.sorted(ids, 0, MAX_UNDECIDED)?;
    Ok(html! {
        @if !shown.is_empty() {
            div.warning {
                (section(viewer, &format!("Undecided ({})", ids.len()), trail, &shown)?)
                @if ids.len() > shown.len() {
                    p.info { "and " (ids.len() - shown.len()) " others" }
                }
                p { "A query contradicts itself, so we can't say if these are results." }
            }
        }
    })
}
