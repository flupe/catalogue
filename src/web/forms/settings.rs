//! What each user can choose about the site.

use maud::{Html, html};
use serde::Deserialize;

use super::{Failure, Problem, inputs::completed, message};
use crate::{editor::Editor, error::Result, model::Name, viewer::Viewer, web::pages::Page};

/// The form, as typed.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    sidebar: Sidebar,
    /// Name of a tag, if `sidebar` is `Tag`.
    tag: String,
    /// Address of the page to go back to.
    pub back: String,
}

/// What the sidebar shows.
#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Sidebar {
    /// All those that the person can see.
    #[default]
    Homes,
    /// What is in a tag.
    Tag,
}

impl Settings {
    /// The current ones. `back` is the page to go back to.
    pub fn of(viewer: &Viewer, back: String) -> Result<Self> {
        let tag = viewer.sidebar_tag()?;
        let name = tag.and_then(|tag| viewer.shortest_name(tag));
        Ok(Self {
            sidebar: name.as_ref().map_or(Sidebar::Homes, |_| Sidebar::Tag),
            tag: name.unwrap_or_default(),
            back,
        })
    }

    pub fn page(&self, problem: Option<&Problem>) -> Page {
        let choice = |value: &str, choice, label| -> Html {
            html! {
                label {
                    input type="radio" name="sidebar" value=(value) checked[choice == self.sidebar];
                    " " (label)
                }
            }
        };
        let contents = html! {
            h1 { "Settings" }
            (message(problem))
            form.fields action="/settings" method="post" {
                input type="hidden" name="back" value=(self.back);
                fieldset.field aria-describedby="sidebar-help" {
                    legend { "Sidebar" }
                    (choice("homes", Sidebar::Homes, "All the homes that you can see"))
                    (choice("tag", Sidebar::Tag, "What is in this tag:"))
                    (completed(html! {
                        input id="sidebar-tag" name="tag" value=(self.tag) data-complete="any-tag"
                            autocomplete="off" spellcheck="false" aria-label="Tag of the sidebar"
                            placeholder="home";
                    }))
                    p.help id="sidebar-help" {
                        "To arrange the sidebar your way, " a href="/add/tag" { "make a tag" }
                        " for it, then add this tag to all the tags and queries that you want there."
                    }
                }
                div.actions { button.main { "Save" } }
            }
        };
        Page::new("Settings", contents).without_tree()
    }

    pub fn save(&self, editor: &Editor) -> std::result::Result<(), Failure> {
        let tag = match self.sidebar {
            Sidebar::Homes => None,
            Sidebar::Tag => {
                let typed = self.tag.trim();
                let name: Name = typed.parse().map_err(Problem::new)?;
                let unknown = || Problem::new(format!("there is no tag called {typed}"));
                Some(editor.viewer.find(&name).ok_or_else(unknown)?)
            }
        };
        Ok(editor.set_sidebar(tag)?)
    }
}
