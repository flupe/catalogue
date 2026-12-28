//! What all the pages have in common.

use maud::{DOCTYPE, Html, html};

use crate::{
    model::Person,
    web::{address, suggestions::Suggestions},
};

/// The contents of a page, without what they all share.
pub struct Page {
    title: String,
    /// The text of the search field.
    search: String,
    contents: Html,
}

impl Page {
    pub fn new(title: &str, contents: Html) -> Self {
        Self {
            title: title.to_owned(),
            search: String::new(),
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

    /// A page with only a sentence.
    pub fn message(text: &str) -> Self {
        Self::new(text, html! { p { (text) } })
    }

    /// The whole page. The suggestions can be missing, if something went wrong.
    pub fn render(&self, header: &Header, suggestions: Option<&Suggestions>) -> Html {
        html! {
            (DOCTYPE)
            html lang="en" {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    // Before the style is there, so that dark mode doesn't start with a flash.
                    meta name="color-scheme" content="light dark";
                    title { (self.title) " - catalogue" }
                    link rel="stylesheet" href="/style.css";
                    @if let Some(suggestions) = suggestions {
                        (suggestions.render())
                        script src="/app.js" defer {}
                    }
                }
                body {
                    header {
                        a id="logo" href="/" { "catalogue" }
                        form id="search" action="/search" {
                            div.complete {
                                input type="search" name="q" value=(self.search)
                                    aria-label="Search" placeholder="under:movies after:30d"
                                    data-complete="query" autocomplete="off" spellcheck="false";
                            }
                        }
                        (account(header))
                    }
                    main { (self.contents) }
                }
            }
        }
    }
}

/// What the top of each page depends on, besides the search field.
#[derive(Clone)]
pub struct Header {
    pub person: Person,
    pub can_login: bool,
    /// Address of the page, to come back to it after a login.
    pub address: String,
}

fn account(header: &Header) -> Html {
    html! {
        @if let Person::User(name) = &header.person {
            nav {
                a.button id="add" href="/add" { "Add" }
                @if header.can_login {
                    form id="account" action="/logout" method="post" {
                        span { (name) }
                        button { "Log out" }
                    }
                } @else {
                    span id="account" { (name) }
                }
            }
        } @else if header.can_login {
            a.button id="login" href=(address::login(&header.address)) { "Log in" }
        }
    }
}
