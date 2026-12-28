//! The results of a search, or of a query.

use maud::{Html, html};

use super::section;
use crate::{engine::Answer, error::Result, model::Kind, viewer::Viewer, web::place::Trail};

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

/// One page of the results, then what is undecided. `trail` is as in [`section`], and
/// `address` is the one of each page.
pub fn results(
    viewer: &Viewer,
    answer: &Answer,
    trail: &Trail,
    page: usize,
    address: impl Fn(usize) -> String,
) -> Result<Html> {
    let pages = answer.results.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let shown = viewer.sorted(&answer.results, (page - 1) * PAGE_SIZE, PAGE_SIZE)?;
    let of_kind = |kind| {
        shown
            .iter()
            .filter(move |entry| entry.object.kind() == kind)
    };
    let undecided = viewer.sorted(&answer.undecided, 0, MAX_UNDECIDED)?;
    Ok(html! {
        (section("Tags", trail, of_kind(Kind::Tag)))
        (section("Queries", trail, of_kind(Kind::Query)))
        (section("Bookmarks", trail, of_kind(Kind::Bookmark)))
        @if pages > 1 {
            nav.pages {
                @if page > 1 { a href=(address(page - 1)) { "Previous" } }
                "Page " (page) " of " (pages)
                @if page < pages { a href=(address(page + 1)) { "Next" } }
            }
        }
        @if !undecided.is_empty() {
            div.warning {
                (section(&format!("Undecided ({})", answer.undecided.len()), trail, &undecided))
                @if answer.undecided.len() > undecided.len() {
                    p.info { "and " (answer.undecided.len() - undecided.len()) " others" }
                }
                p { "A query contradicts itself, so we can't say if these are results." }
            }
        }
    })
}
