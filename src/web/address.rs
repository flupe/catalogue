//! The addresses of our pages, for links and forms. See `routes.rs` for what is
//! there.

use url::form_urlencoded;

use super::place::Place;

pub fn object(place: &Place) -> String {
    in_place(format!("/o/{}", place.id), place, &[])
}

/// The other bookmarks with the same address, on the page of a bookmark.
pub fn versions(place: &Place) -> String {
    object(place) + "#versions"
}

/// `action` is what to do with the object, like `edit`.
pub fn object_action(place: &Place, action: &str) -> String {
    in_place(format!("/o/{}/{action}", place.id), place, &[])
}

/// One page of the bookmarks of a tag or query: only those directly inside, or all.
pub fn bookmarks_page(place: &Place, direct: bool, page: usize) -> String {
    let page = page.to_string();
    let mut parameters = vec![];
    if direct {
        parameters.push(("direct", "true"));
    }
    if page != "1" {
        parameters.push(("page", &page));
    }
    in_place(format!("/o/{}", place.id), place, &parameters)
}

pub fn search(formula: &str) -> String {
    with_parameters("/search", &[("q", formula)])
}

/// One page of the results of a search.
pub fn search_page(formula: &str, page: usize) -> String {
    with_parameters("/search", &[("q", formula), ("page", &page.to_string())])
}

/// One page of what isn't in one's home.
pub fn not_filed(page: usize) -> String {
    with_parameters("/not-filed", &[("page", &page.to_string())])
}

/// The form to save a search.
pub fn new_query(formula: &str) -> String {
    with_parameters("/add/query", &[("formula", formula)])
}

/// `back` is where to go after the login.
pub fn login(back: &str) -> String {
    with_parameters("/login", &[("to", back)])
}

/// Adds the path that was followed, if there is one.
fn in_place(path: String, place: &Place, parameters: &[(&str, &str)]) -> String {
    let via = place.via.to_string();
    let mut parameters = parameters.to_vec();
    if !via.is_empty() {
        parameters.push(("via", &via));
    }
    if parameters.is_empty() {
        path
    } else {
        with_parameters(&path, &parameters)
    }
}

/// Like `/search?q=kind%3Atag`.
fn with_parameters(path: &str, parameters: &[(&str, &str)]) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(parameters)
        .finish();
    format!("{path}?{query}")
}
