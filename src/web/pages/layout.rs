//! What all the pages have in common.

use maud::{DOCTYPE, Html, html};

use crate::{
    model::{Id, Person},
    web::{
        address,
        files::{APP, STYLE, TREE, TREE_WIDTH},
        place::Trail,
        suggestions::Suggestions,
    },
};

/// The contents of a page, without what they all share.
pub struct Page {
    title: String,
    /// The text of the search field.
    search: String,
    /// Where to open the tree, if there is one.
    pub path: Option<Trail>,
    /// There is only room for it on the home page.
    tree_on_phones: bool,
    contents: Html,
}

impl Page {
    pub fn new(title: &str, contents: Html) -> Self {
        Self {
            title: title.to_owned(),
            search: String::new(),
            path: Some(Trail::default()),
            tree_on_phones: false,
            contents,
        }
    }

    /// The text will also be in the search field.
    pub fn with_search(self, text: &str) -> Self {
        Self {
            search: text.to_owned(),
            ..self
        }
    }

    /// The page of a tag, a query, or something inside it, which has this path.
    pub fn at(self, path: Trail) -> Self {
        Self {
            path: Some(path),
            ..self
        }
    }

    /// For forms, which are better alone.
    pub fn without_tree(self) -> Self {
        Self { path: None, ..self }
    }

    pub fn with_tree_on_phones(self) -> Self {
        Self {
            tree_on_phones: true,
            ..self
        }
    }

    /// A page with only a sentence.
    pub fn message(text: &str) -> Self {
        Self::new(text, html! { p { (text) } })
    }

    /// The whole page. The suggestions are only for those who can type
    /// something, and are missing if something went wrong.
    pub fn render(
        &self,
        header: &Header,
        suggestions: Option<&Suggestions>,
        tree: Option<&Html>,
    ) -> Html {
        html! {
            (DOCTYPE)
            html lang="en" {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    // Before the style is there, so that dark mode doesn't start with a flash.
                    meta name="color-scheme" content="light dark";
                    title { (self.title) " - catalogue" }
                    link rel="stylesheet" href=(STYLE.address());
                    @if let Some(suggestions) = suggestions {
                        (suggestions.render())
                        script src=(APP.address()) defer {}
                    }
                }
                body {
                    header {
                        a id="logo" href="/" { "catalogue" }
                        div id="bar" {
                            (search(header, &self.search))
                            (account(header))
                        }
                    }
                    @if let Some(tree) = tree {
                        nav id="tree" class=[self.tree_on_phones.then_some("on-phones")] aria-label="Hierarchy" {
                            (tree)
                        }
                        script src=(TREE.address()) {}
                    }
                    script src=(TREE_WIDTH.address()) {}
                    main { div #page { (self.contents) } }
                }
            }
        }
    }
}

/// What the top of each page depends on, besides the search field.
#[derive(Clone)]
pub struct Header {
    pub person: Person,
    /// Their home, if it's known: a page about an error can't read it.
    pub home: Option<Id>,
    pub can_login: bool,
    /// Address of the page, to come back to it after a login.
    pub address: String,
}

/// The search field. Visitors can see it, but not use it.
fn search(header: &Header, text: &str) -> Html {
    html! {
        form id="search" action="/search" {
            div.complete {
                @if header.person.is_user() {
                    input type="search" name="q" value=(text) aria-label="Search"
                        placeholder="under:movies after:30d" data-complete="query"
                        autocomplete="off" spellcheck="false";
                } @else {
                    input type="search" aria-label="Search" placeholder="Log in to search" disabled;
                }
            }
        }
    }
}

fn account(header: &Header) -> Html {
    let name = |name| {
        html! {
            @if let Some(home) = header.home {
                a href=(address::object(&home.into())) { (name) }
            } @else {
                span { (name) }
            }
        }
    };
    html! {
        @if let Person::User(user) = &header.person {
            nav {
                a.button id="add" href="/add" { "Add" }
                @if header.can_login {
                    form id="account" action="/logout" method="post" {
                        (name(user))
                        button { "Log out" }
                    }
                } @else {
                    div id="account" { (name(user)) }
                }
            }
        } @else if header.can_login {
            a.button id="login" href=(address::login(&header.address)) { "Log in" }
        }
    }
}
