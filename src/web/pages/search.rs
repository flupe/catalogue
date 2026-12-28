//! Searches.

use maud::{Html, html};

use super::{
    Page,
    results::{broken, results},
};
use crate::{
    error::Result,
    formula::{Formula, SyntaxError},
    viewer::Viewer,
    web::{address, place::Trail},
};

pub fn search(viewer: &Viewer, text: &str, page: usize) -> Result<Page> {
    if text.trim().is_empty() {
        return Ok(Page::new("Search", html! {}));
    }
    let contents = match viewer.parse(text)? {
        Err(error) => html! { div.warning { (syntax_error(text, &error)) } },
        Ok(formula) => html! {
            @if viewer.person.is_user() {
                p { a href=(address::new_query(text)) { "Save as a query" } }
            }
            (answer(viewer, text, &formula, page)?)
        },
    };
    Ok(Page::new(text, contents).with_search(text))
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
pub fn answer(viewer: &Viewer, text: &str, formula: &Formula, page: usize) -> Result<Html> {
    let Some(answer) = viewer.search(formula)? else {
        return Ok(broken());
    };
    let count = answer.results.len();
    Ok(html! {
        p.info { (count) @if count == 1 { " result" } @else { " results" } }
        (results(viewer, &answer, &Trail::default(), page, |page| address::search_page(text, page))?)
    })
}
