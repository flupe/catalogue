//! The HTML of the forms, and how to understand what they send. What is then done
//! with it is in `actions.rs`.

use maud::{Html, html};
use rusqlite::Result;
use serde::Deserialize;

use super::pages::{Page, link};
use crate::{
    editor::Editor,
    model::{Content, Id, Kind, Object, Person},
    store::Entry,
    viewer::Viewer,
};

/// The contents of a form, as typed, so that nothing is lost when it's shown again
/// with an error. The same type serves for all kinds of objects, which each use some
/// of the fields.
///
/// The address of a new form can contain some of them, to fill it: `/add?url=...`.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub url: String,
    pub title: String,
    pub key: String,
    pub formula: String,
    pub open: bool,
    /// Names, separated by spaces.
    pub tags: String,
    pub description: String,
    /// Like `u:lucas`. If it's empty, whoever fills the form.
    pub owner: String,
    pub see: See,
    /// If `see` is `People`: persons, separated by spaces.
    pub people: String,
    /// The button that was used.
    #[serde(rename = "do")]
    pub button: String,
    /// Has the creation of unknown tags already been accepted?
    pub create: bool,
}

/// Who can see an object, in addition to its owner.
#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum See {
    Owner,
    #[default]
    Signed,
    Public,
    People,
}

/// What a form is for.
#[derive(Clone, Copy)]
pub enum Purpose {
    New,
    Edit(Id),
}

/// Why a form is shown again.
pub enum Problem {
    /// The form offers to create them.
    UnknownTags(Vec<String>),
    Other(Html),
}

impl<T: ToString> From<T> for Problem {
    fn from(message: T) -> Self {
        Self::Other(html! { (message.to_string()) })
    }
}

impl Fields {
    pub fn of_object(viewer: &Viewer, object: &Object) -> Result<Self> {
        let mut fields = Self {
            title: object.title.clone(),
            key: object.key().map(ToString::to_string).unwrap_or_default(),
            description: object.description.clone(),
            owner: object.owner.to_string(),
            ..Self::default()
        };
        match &object.content {
            Content::Bookmark { url } => fields.url = url.to_string(),
            Content::Tag { .. } => {}
            Content::Query { formula, open, .. } => {
                fields.formula = viewer.display(formula)?.0;
                fields.open = *open;
            }
        }
        fields.see = match object.readers[..] {
            [] => See::Owner,
            [Person::SignedUsers] => See::Signed,
            [Person::Public] => See::Public,
            _ => {
                let people: Vec<_> = object.readers.iter().map(Person::to_string).collect();
                fields.people = people.join(" ");
                See::People
            }
        };
        Ok(fields)
    }

    pub fn owner(&self, editor: &Editor) -> std::result::Result<Person, Problem> {
        if self.owner.is_empty() {
            Ok(editor.viewer.person.clone())
        } else {
            Ok(self.owner.parse()?)
        }
    }

    pub fn readers(&self) -> std::result::Result<Vec<Person>, Problem> {
        let mut people = self.people.split_whitespace();
        match self.see {
            See::People => Ok(people
                .map(str::parse)
                .collect::<std::result::Result<_, _>>()?),
            // Ignoring them could show the object to more people than intended.
            _ if people.next().is_some() => Err("you listed people who can see it, but chose \
                another option: choose \"Its owner and\", or empty the list"
                .into()),
            See::Owner => Ok(vec![]),
            See::Signed => Ok(vec![Person::SignedUsers]),
            See::Public => Ok(vec![Person::Public]),
        }
    }
}

/// To add or edit an object. `after` is shown under the form.
pub fn page(
    editor: &Editor,
    purpose: Purpose,
    kind: Kind,
    fields: &Fields,
    problem: Option<&Problem>,
    after: Html,
) -> Page {
    let (heading, action, submit) = match (purpose, kind) {
        (Purpose::New, Kind::Bookmark) => ("Add a bookmark", "/add".to_owned(), "Add"),
        (Purpose::New, Kind::Tag) => ("New tag", "/add/tag".to_owned(), "Create"),
        (Purpose::New, Kind::Query) => ("New query", "/add/query".to_owned(), "Create"),
        (Purpose::Edit(id), _) => ("Edit", format!("/o/{id}/edit"), "Save"),
    };
    let is_new = matches!(purpose, Purpose::New);
    let title = field("title", "Title", "", text("title", &fields.title));
    let key = field(
        "key",
        "Name",
        "Used in searches, like under:movies.",
        text("key", &fields.key),
    );
    let contents = html! {
        h1 { (heading) }
        @if is_new && kind == Kind::Bookmark {
            p.info {
                "Or create a " a href="/add/tag" { "tag" }
                " or a " a href="/add/query" { "query" } "."
            }
        }
        (other_problem(problem))
        form.fields action=(action) method="post" {
            (default_button())
            @match kind {
                Kind::Bookmark => {
                    (field("url", "Address", "", html! {
                        input id="url" name="url" type="url" value=(fields.url) required
                            placeholder="https://";
                    }))
                    (title)
                    @if is_new { (tags("Tags", "Separated by spaces.", &fields.tags, problem)) }
                }
                Kind::Tag => {
                    (title) (key)
                    @if is_new {
                        (tags("Inside", "Tags that contain this one.", &fields.tags, problem))
                    }
                }
                Kind::Query => {
                    (field("formula", "Formula", "The same language as in the search box.",
                        completed(html! {
                            input id="formula" name="formula" value=(fields.formula)
                                data-complete="query" autocomplete="off" spellcheck="false";
                        })))
                    (title) (key)
                    div.field {
                        label {
                            input type="checkbox" name="open" value="true" checked[fields.open];
                            " Its results also belong to its tags"
                        }
                        p.help {
                            "For example, to put everything from a site under a tag. Otherwise, \
                             only the query itself is placed there."
                        }
                    }
                }
            }
            (field("description", "Description", "", html! {
                // The first line break is ignored by browsers.
                textarea id="description" name="description" { "\n" (fields.description) }
            }))
            (owner(editor, fields))
            (readers(fields))
            div.actions {
                button name="do" value="save" { (submit) }
                @match purpose {
                    // Before having chosen a title and a name
                    Purpose::New if kind == Kind::Query => {
                        button name="do" value="preview" formnovalidate { "Preview" }
                    }
                    Purpose::New => {}
                    Purpose::Edit(id) => a href=(format!("/o/{id}")) { "Cancel" }
                }
            }
        }
        (after)
    };
    Page::new(heading, contents)
}

pub fn delete(id: Id) -> Html {
    html! {
        h2 { "Delete" }
        p.help { "It goes to the trash, where its owners can restore it." }
        form.fields action=(format!("/o/{id}/delete")) method="post" {
            button { "Move to trash" }
        }
    }
}

/// On the page of each object.
pub fn add_tags(id: Id) -> Html {
    html! {
        form action=(format!("/o/{id}/tag")) method="post" {
            (completed(html! {
                input name="tags" data-complete="tag" autocomplete="off" spellcheck="false"
                    aria-label="Add tags" placeholder="tag" required;
            }))
            button { "Tag" }
        }
    }
}

/// The same, when something is wrong.
pub fn add_tags_again(entry: &Entry, typed: &str, problem: &Problem) -> Page {
    let heading = format!("Tag {}", entry.object.title);
    let contents = html! {
        h1 { (heading) }
        (other_problem(Some(problem)))
        form.fields action=(format!("/o/{}/tag", entry.id)) method="post" {
            (default_button())
            (tags("Tags", "", typed, Some(problem)))
            div.actions {
                button name="do" value="save" { "Tag" }
                a href=(format!("/o/{}", entry.id)) { "Cancel" }
            }
        }
    };
    Page::new(&heading, contents)
}

/// The address of a new bookmark is already known. The form keeps what was typed.
pub fn already_there(fields: &Fields, existing: &[Entry]) -> Page {
    let see = match fields.see {
        See::Owner => "owner",
        See::Signed => "signed",
        See::Public => "public",
        See::People => "people",
    };
    let create = fields.create.to_string();
    let contents = html! {
        h1 { "This address is already here" }
        form.fields action="/add" method="post" {
            @for (name, value) in [
                ("url", fields.url.as_str()), ("title", &fields.title), ("tags", &fields.tags),
                ("description", &fields.description), ("owner", &fields.owner), ("see", see),
                ("people", &fields.people), ("create", &create),
            ] {
                input type="hidden" name=(name) value=(value);
            }
            ul {
                @for entry in existing {
                    li {
                        (link(entry)) " " span.info { "by u:" (entry.object.creator) } " "
                        @if !fields.tags.trim().is_empty() {
                            button name="do" value=(format!("use-{}", entry.id)) {
                                "Add my tags to it"
                            }
                        }
                    }
                }
            }
            div.actions { button name="do" value="separate" { "Add a separate bookmark" } }
            p.help { "A separate bookmark has its own title, description and readers." }
        }
    };
    Page::new("Already there", contents)
}

/// `name` is also the id of the field, for the label.
fn field(name: &str, label: &str, help: &str, control: Html) -> Html {
    html! {
        div.field {
            label for=(name) { (label) }
            (control)
            @if !help.is_empty() { p.help { (help) } }
        }
    }
}

fn text(name: &str, value: &str) -> Html {
    html! { input id=(name) name=(name) value=(value) required; }
}

/// Leaves room for the suggestions of `app.js`, under a field with `data-complete`.
fn completed(input: Html) -> Html {
    html! { div.complete { (input) } }
}

/// The Enter key does what the first button of a form does.
fn default_button() -> Html {
    html! { button.default name="do" value="save" tabindex="-1" aria-hidden="true" { "Save" } }
}

fn other_problem(problem: Option<&Problem>) -> Html {
    html! {
        @if let Some(Problem::Other(message)) = problem { div.error role="alert" { (message) } }
    }
}

fn tags(label: &str, help: &str, typed: &str, problem: Option<&Problem>) -> Html {
    let field = field(
        "tags",
        label,
        help,
        completed(html! {
            input id="tags" name="tags" value=(typed) data-complete="tag" autocomplete="off"
                spellcheck="false";
        }),
    );
    html! {
        @if let Some(Problem::UnknownTags(names)) = problem {
            div.error {
                (field)
                p role="alert" {
                    "These tags don't exist: "
                    @for (i, name) in names.iter().enumerate() {
                        @if i > 0 { ", " }
                        code { (name) }
                    }
                    ". Fix them, or: "
                    button name="do" value="create" { "Create and add them" }
                }
            }
        } @else {
            (field)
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
        (See::Owner, "owner", "Only its owner"),
        (See::Signed, "signed", "Everyone signed in"),
        (See::Public, "public", "Everyone, even without an account"),
        (See::People, "people", "Its owner and:"),
    ];
    html! {
        fieldset.field {
            legend { "Who can see it" }
            @for (see, value, label) in options {
                label {
                    input type="radio" name="see" value=(value) checked[see == fields.see];
                    " " (label)
                }
            }
            (completed(html! {
                input id="people" name="people" value=(fields.people) data-complete="person"
                    autocomplete="off" spellcheck="false" aria-label="Other people"
                    placeholder="u:peio g:cinema";
            }))
        }
    }
}
