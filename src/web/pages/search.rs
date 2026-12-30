//! Searches.

use maud::{Html, html};

use super::{
    Page,
    formula::formula as pretty,
    results::{broken, results},
};
use crate::{
    formula::{Formula, SyntaxError},
    viewer::Viewer,
    web::address,
};

pub fn search(viewer: &Viewer, text: &str, page: usize) -> Page {
    if text.trim().is_empty() {
        return Page::new("Search", html! { h1.unseen { "Search" } });
    }
    let contents = match viewer.parse(text) {
        Err(error) => html! { div.warning { (syntax_error(text, &error)) } },
        Ok(formula) => html! {
            div.with-link {
                (pretty(viewer, &formula))
                a href=(address::new_query(text)) { "Save as a query" }
            }
            (answer(viewer, text, &formula, page))
        },
    };
    let contents = html! {
        h1.unseen { "Search: " (text) }
        (contents)
    };
    Page::new(text, contents).with_search(text)
}

/// Shows where the problem is in the formula.
pub fn syntax_error(text: &str, error: &SyntaxError) -> Html {
    // On one line, so that the arrow is under the problem.
    let line = text.replace(char::is_whitespace, " ");
    html! {
        pre { (line) "\n" (" ".repeat(error.position)) "^" }
        p { (error.message) }
    }
}

/// The results of a formula. `text` is how it was typed.
pub fn answer(viewer: &Viewer, text: &str, formula: &Formula, page: usize) -> Html {
    let Some(answer) = viewer.search(formula) else {
        return broken();
    };
    let count = answer.results.len();
    html! {
        p.info { (count) @if count == 1 { " result" } @else { " results" } }
        (results(viewer, &answer, page, |page| address::search_page(text, page)))
    }
}
