//! The addresses of our pages, for links and forms. See `routes.rs` for what is
//! there.

use url::form_urlencoded;

use crate::model::Id;

pub fn object(id: Id) -> String {
    format!("/o/{id}")
}

/// `action` is what to do with the object, like `edit`.
pub fn object_action(id: Id, action: &str) -> String {
    format!("/o/{id}/{action}")
}

/// One page of the contents of an object.
pub fn object_page(id: Id, page: usize) -> String {
    with_parameters(&object(id), &[("page", &page.to_string())])
}

pub fn search(formula: &str) -> String {
    with_parameters("/search", &[("q", formula)])
}

/// One page of the results of a search.
pub fn search_page(formula: &str, page: usize) -> String {
    with_parameters("/search", &[("q", formula), ("page", &page.to_string())])
}

/// The form to save a search.
pub fn new_query(formula: &str) -> String {
    with_parameters("/add/query", &[("formula", formula)])
}

/// `back` is where to go after the login.
pub fn login(back: &str) -> String {
    with_parameters("/login", &[("to", back)])
}

/// Like `/search?q=kind%3Atag`.
fn with_parameters(path: &str, parameters: &[(&str, &str)]) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(parameters)
        .finish();
    format!("{path}?{query}")
}
