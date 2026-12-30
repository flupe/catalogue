//! What all the pages have in common.

use maud::{DOCTYPE, Html, html};

use super::icon::{gear, icon, moon, screen, sun, tray};
use crate::{
    model::{Id, Kind, Person},
    web::{address, assets, place::Trail, suggestions::Suggestions},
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
    /// The name of the tag that the Add menu proposes, or nothing.
    add_to: String,
    contents: Html,
}

impl Page {
    pub fn new(title: &str, contents: Html) -> Self {
        Self {
            title: title.to_owned(),
            search: String::new(),
            path: Some(Trail::default()),
            tree_on_phones: false,
            add_to: String::new(),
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

    /// What is added from this page goes in this tag, unless they choose another.
    pub fn adding_to(self, tag: String) -> Self {
        Self {
            add_to: tag,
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
        Self::new(text, html! { h1.sentence { (text) } })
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
                    link rel="stylesheet" href=(assets::address("style.css"));
                    script src=(assets::address("prelude.js")) {}
                    script src=(assets::address("theme.js")) {}
                    @if let Some(suggestions) = suggestions {
                        (suggestions.render())
                        script src=(assets::address("app.js")) defer {}
                    }
                }
                body {
                    a.button id="skip" href="#page" { "Skip to the page" }
                    header { (search(header, &self.search)) }
                    aside id="side" aria-label="Sidebar" {
                        div id="top" {
                            a id="logo" href="/" { "catalogue" }
                            @if header.person.is_user() { (add(&self.add_to)) }
                        }
                        @if let Some(tree) = tree {
                            nav id="tree" class=[self.tree_on_phones.then_some("on-phones")] aria-label="Hierarchy" {
                                (tree)
                            }
                        }
                        div id="bottom" {
                            (account(header))
                            (themes())
                        }
                        @if tree.is_some() { script src=(assets::address("tree.js")) {} }
                    }
                    script src=(assets::address("tree-width.js")) {}
                    main { div #page tabindex="-1" { (self.contents) } }
                }
            }
        }
    }
}

/// The switch between light and dark mode. `theme.js` shows it, and does the rest.
fn themes() -> Html {
    let choices = [
        ("light", "Light", sun()),
        ("dark", "Dark", moon()),
        ("system", "Like the system", screen()),
    ];
    html! {
        div id="theme" role="radiogroup" aria-label="Colors" hidden {
            @for (value, label, icon) in choices {
                label title=(label) {
                    input type="radio" name="theme" value=(value) aria-label=(label);
                    (icon)
                }
            }
        }
    }
}

/// What each page depends on, besides its contents.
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
        form id="search" role="search" action="/search" {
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

/// Adds a bookmark, or something else from a menu, which `app.js` closes. The forms propose
/// this tag, if there is one.
fn add(tag: &str) -> Html {
    html! {
        div id="add" {
            a.button href=(address::add("/add", tag)) { "Add" }
            details {
                summary.button aria-label="Add something else" title="Add something else" {}
                ul {
                    li { a href=(address::add("/add/tag", tag)) { (icon(Kind::Tag)) "Tag" } }
                    li { a href=(address::add("/add/query", tag)) { (icon(Kind::Query)) "Query" } }
                    li { a href="/import" { (tray()) "Import bookmarks" } }
                }
            }
        }
    }
}

/// Who is logged in, or how to do it. Without a login, the buttons do nothing: they are
/// only there to work on the design.
fn account(header: &Header) -> Html {
    html! {
        div id="account" {
            @let person = &header.person;
            @if person.is_user() {
                // From the settings themselves, still the page before.
                @let settings = if header.address.starts_with("/settings") {
                    header.address.clone()
                } else {
                    address::settings(&header.address)
                };
                @if let Some(home) = header.home {
                    a href=(address::object(&home.into())) title=(person) { (person) }
                } @else {
                    span title=(person) { (person) }
                }
                a.button.round href=(settings) title="Settings" aria-label="Settings" { (gear()) }
                @if header.can_login {
                    form action="/logout" method="post" { button { "Log out" } }
                } @else {
                    button type="button" { "Log out" }
                }
            } @else if header.can_login {
                a.button href=(address::login(&header.address)) { "Log in" }
            } @else {
                button type="button" { "Log in" }
            }
        }
    }
}
