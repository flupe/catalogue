//! The form to add or edit an object.

use maud::{Html, html};

use super::{
    Button, Fields, Problem, See,
    inputs::{completed, default_button, field, message, tags, text},
};
use crate::{
    editor::Editor,
    model::{Kind, Person},
    web::{address, pages::Page, place::Place},
};

pub struct ObjectForm<'a> {
    purpose: Purpose<'a>,
    kind: Kind,
    fields: &'a Fields,
    problem: Option<Problem>,
    preview: Option<Html>,
}

#[derive(Clone, Copy)]
pub enum Purpose<'a> {
    New,
    Edit(&'a Place),
}

impl<'a> ObjectForm<'a> {
    pub fn new(purpose: Purpose<'a>, kind: Kind, fields: &'a Fields) -> Self {
        Self {
            purpose,
            kind,
            fields,
            problem: None,
            preview: None,
        }
    }

    /// Explains what is wrong.
    pub fn with_problem(self, problem: Problem) -> Self {
        Self {
            problem: Some(problem),
            ..self
        }
    }

    /// Shows the results of a query under the form.
    pub fn with_preview(self, results: Html) -> Self {
        Self {
            preview: Some(results),
            ..self
        }
    }

    pub fn page(&self, editor: &Editor) -> Page {
        let (heading, action, submit) = match (self.purpose, self.kind) {
            (Purpose::New, Kind::Bookmark) => ("Add a bookmark", "/add".to_owned(), "Add"),
            (Purpose::New, Kind::Tag) => ("New tag", "/add/tag".to_owned(), "Create"),
            (Purpose::New, Kind::Query) => ("New query", "/add/query".to_owned(), "Create"),
            (Purpose::Edit(place), _) => ("Edit", address::object_action(place, "edit"), "Save"),
        };
        let contents = html! {
            h1 { (heading) }
            @if matches!(self.purpose, Purpose::New) && self.kind == Kind::Bookmark {
                p.info {
                    "Or create a " a href="/add/tag" { "tag" }
                    " or a " a href="/add/query" { "query" } "."
                }
            }
            (message(self.problem.as_ref()))
            form.fields action=(action) method="post" {
                (default_button())
                @match self.kind {
                    Kind::Bookmark => (self.bookmark()),
                    Kind::Tag => (self.tag()),
                    Kind::Query => (self.query()),
                }
                (field("description", "Description", "In Markdown.", html! {
                    // The first line break is ignored by browsers.
                    textarea id="description" name="description" {
                        "\n" (self.fields.description)
                    }
                }))
                (owner(editor, self.fields))
                (readers(self.fields))
                div.actions {
                    button.main name="do" value=(Button::Save) { (submit) }
                    @match self.purpose {
                        // Before having chosen a title and a name
                        Purpose::New if self.kind == Kind::Query => {
                            button name="do" value=(Button::Preview) formnovalidate { "Preview" }
                        }
                        Purpose::New => {}
                        Purpose::Edit(place) => a href=(address::object(place)) { "Cancel" }
                    }
                }
            }
            @if let Some(results) = &self.preview { h2 { "Preview" } (results) }
            @if let Purpose::Edit(place) = self.purpose { (delete(place)) }
        };
        Page::new(heading, contents)
    }

    // The next three return the fields that only some kinds have.

    fn bookmark(&self) -> Html {
        html! {
            (field("url", "Address", "", html! {
                input id="url" name="url" type="url" value=(self.fields.url) required
                    placeholder="https://";
            }))
            (self.title())
            (self.tags("Tags", "Separated by commas."))
        }
    }

    fn tag(&self) -> Html {
        html! {
            (self.title())
            (self.key())
            (self.tags("Inside", "Tags that contain this one, separated by commas."))
        }
    }

    fn query(&self) -> Html {
        html! {
            (field("formula", "Formula", "The same language as in the search box.",
                completed(html! {
                    input id="formula" name="formula" value=(self.fields.formula)
                        data-complete="query" autocomplete="off" spellcheck="false";
                })))
            (self.title())
            (self.key())
            div.field {
                label {
                    input type="checkbox" name="open" value="true" checked[self.fields.open];
                    " Its results also belong to its tags"
                }
                p.help {
                    "For example, to put everything from a site under a tag. Otherwise, only \
                     the query itself is placed there."
                }
            }
        }
    }

    fn title(&self) -> Html {
        field("title", "Title", "", text("title", &self.fields.title))
    }

    fn key(&self) -> Html {
        let input = text("key", &self.fields.key);
        field("key", "Name", "Used in searches, like under:movies.", input)
    }

    /// Only for something new. Later, this is done from its page.
    fn tags(&self, label: &str, help: &str) -> Html {
        html! {
            @if matches!(self.purpose, Purpose::New) {
                (tags(label, help, &self.fields.tags, self.problem.as_ref()))
            }
        }
    }
}

fn owner(editor: &Editor, fields: &Fields) -> Html {
    let select = html! {
        select id="owner" name="owner" {
            @for person in editor.viewer.identities() {
                option value=(person) selected[person.to_string() == fields.owner] {
                    @match person {
                        Person::User(_) => "Me",
                        Person::Group(_) => (person),
                        Person::SignedUsers => "Everyone signed in",
                        Person::Public => "Everyone",
                    }
                }
            }
        }
    };
    field("owner", "Owner", "Who can change or delete it.", select)
}

fn readers(fields: &Fields) -> Html {
    let options = [
        (See::Owner, "Only its owner"),
        (See::Signed, "Everyone signed in"),
        (See::Public, "Everyone, even without an account"),
        (See::People, "Its owner and:"),
    ];
    html! {
        fieldset.field {
            legend { "Who can see it" }
            @for (see, label) in options {
                label {
                    input type="radio" name="see" value=(see) checked[see == fields.see];
                    " " (label)
                }
            }
            (completed(html! {
                input id="people" name="people" value=(fields.people) data-complete="person"
                    autocomplete="off" spellcheck="false" aria-label="Other people"
                    placeholder="~peio @cinema";
            }))
        }
    }
}

fn delete(place: &Place) -> Html {
    html! {
        h2 { "Delete" }
        p.help { "It goes to the trash, where its owners can restore it." }
        form.fields action=(address::object_action(place, "delete")) method="post" {
            button { "Move to trash" }
        }
    }
}
