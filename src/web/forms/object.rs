//! The form to add or edit an object.

use maud::{Html, html};

use super::{
    Button, Fields, Problem, See,
    inputs::{completed, default_button, field, message, tags},
};
use crate::{
    editor::Editor,
    model::{Kind, Object, Person},
    web::{address, pages::Page, place::Place},
};

pub struct ObjectForm<'a> {
    purpose: Purpose<'a>,
    kind: Kind,
    fields: &'a Fields,
    problem: Option<Problem>,
    preview: Option<Html>,
    /// Address of the site, to offer a link that adds the current page.
    bookmarklet_to: Option<String>,
}

#[derive(Clone, Copy)]
pub enum Purpose<'a> {
    New,
    /// A home keeps its name and owner.
    Edit {
        place: &'a Place,
        is_home: bool,
    },
}

impl<'a> Purpose<'a> {
    /// `old` is the object before the change.
    pub fn edit(place: &'a Place, old: &Object) -> Self {
        Self::Edit {
            place,
            is_home: old.is_home(),
        }
    }
}

impl<'a> ObjectForm<'a> {
    pub fn new(purpose: Purpose<'a>, kind: Kind, fields: &'a Fields) -> Self {
        Self {
            purpose,
            kind,
            fields,
            problem: None,
            preview: None,
            bookmarklet_to: None,
        }
    }

    /// Offers a link that adds the current page, if this form is for a bookmark and
    /// doesn't already come from there.
    pub fn with_bookmarklet(self, site_url: String) -> Self {
        let is_useful = self.kind == Kind::Bookmark && self.fields.url.is_empty();
        Self {
            bookmarklet_to: is_useful.then_some(site_url),
            ..self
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
            (Purpose::Edit { place, .. }, _) => {
                ("Edit", address::object_action(place, "edit"), "Save")
            }
        };
        let contents = html! {
            h1 { (heading) }
            @if matches!(self.purpose, Purpose::New) && self.kind == Kind::Bookmark {
                p.info {
                    "Or create a " a href=(address::add("/add/tag", &self.fields.tags)) { "tag" }
                    " or a " a href=(address::add("/add/query", &self.fields.tags)) { "query" }
                    ", or " a href="/import" { "import" } " the bookmarks of your browser."
                }
            }
            @if let Some(site_url) = &self.bookmarklet_to { (bookmarklet(site_url)) }
            (message(self.problem.as_ref()))
            form.fields action=(action) method="post" {
                (default_button())
                @if matches!(self.purpose, Purpose::Edit { .. }) {
                    input type="hidden" name="version" value=(self.fields.version);
                }
                @match self.kind {
                    Kind::Bookmark => (self.bookmark(editor)),
                    Kind::Tag => (self.tag(editor)),
                    Kind::Query => (self.query(editor)),
                }
                (field("description", "Description", "In Markdown.", html! {
                    // The first line break is ignored by browsers.
                    textarea id="description" name="description" aria-describedby="description-help" {
                        "\n" (self.fields.description)
                    }
                }))
                div.row {
                    (owner(editor, self.fields, self.is_home()))
                    (readers(self.fields))
                }
                div.actions {
                    button.main name="do" value=(Button::Save) { (submit) }
                    @match self.purpose {
                        // Before having chosen a title and a name
                        Purpose::New if self.kind == Kind::Query => {
                            button name="do" value=(Button::Preview) formnovalidate { "Preview" }
                        }
                        Purpose::New => {}
                        Purpose::Edit { place, .. } => a href=(address::object(place)) { "Cancel" }
                    }
                }
            }
            @if let Some(results) = &self.preview { h2 { "Preview" } (results) }
        };
        Page::new(heading, contents).without_tree()
    }

    fn is_home(&self) -> bool {
        matches!(self.purpose, Purpose::Edit { is_home: true, .. })
    }

    // The next three return the fields that only some kinds have.

    fn bookmark(&self, editor: &Editor) -> Html {
        html! {
            (field("url", "Address", "", html! {
                input id="url" name="url" type="url" value=(self.fields.url) required
                    placeholder="https://";
            }))
            (self.title())
            (self.tags(editor, "Separated by commas."))
        }
    }

    fn tag(&self, editor: &Editor) -> Html {
        html! {
            div.row {
                (self.title())
                (self.key())
            }
            (self.containing_tags(editor))
        }
    }

    fn query(&self, editor: &Editor) -> Html {
        html! {
            (field("formula", "Formula", "The same language as in the search box.",
                completed(html! {
                    input id="formula" name="formula" value=(self.fields.formula)
                        data-complete="query" autocomplete="off" spellcheck="false"
                        aria-describedby="formula-help";
                })))
            div.row {
                (self.title())
                (self.key())
            }
            (self.containing_tags(editor))
            div.field {
                label {
                    input type="checkbox" name="open" value="true" checked[self.fields.open]
                        aria-describedby="open-help";
                    " Its results also belong to its tags"
                }
                p.help id="open-help" {
                    "For example, to put everything from a site under a tag. Otherwise, only \
                     the query itself is placed there."
                }
            }
        }
    }

    fn title(&self) -> Html {
        field(
            "title",
            "Title",
            "",
            html! {
                input id="title" name="title" value=(self.fields.title) required;
            },
        )
    }

    fn key(&self) -> Html {
        if self.is_home() {
            let input = html! {
                input id="key" value=(self.fields.key) disabled aria-describedby="key-help";
                // Browsers don't send a disabled field.
                input type="hidden" name="key" value=(self.fields.key);
            };
            return field("key", "Name", "The name of a home can't change.", input);
        }
        let input = html! {
            input id="key" name="key" value=(self.fields.key) required aria-describedby="key-help";
        };
        field("key", "Name", "Used in searches, like under:movies.", input)
    }

    fn containing_tags(&self, editor: &Editor) -> Html {
        let help = "Tags that contain it, separated by commas. Your own home is \"home\", and \
                    the one that everyone shares is \"public/home\".";
        self.tags(editor, help)
    }

    /// Only those that this person can remove are in the field.
    fn tags(&self, editor: &Editor, help: &str) -> Html {
        let fixed = match self.purpose {
            Purpose::New => vec![],
            Purpose::Edit { place, .. } => editor.viewer.tags_of(place.id),
        };
        let fixed = (fixed.iter())
            .filter(|tag| !editor.viewer.can_change(&tag.object))
            .filter_map(|tag| tag.object.full_name());
        let fixed = fixed.collect::<Vec<_>>().join(", ");
        let help = if fixed.is_empty() {
            help.to_owned()
        } else {
            format!("{help} Also in {fixed}, which only its owners can change.")
        };
        html! {
            input type="hidden" name="tags_before" value=(self.fields.tags_before);
            (tags(&help, &self.fields.tags, self.problem.as_ref()))
        }
    }
}

fn owner(editor: &Editor, fields: &Fields, is_home: bool) -> Html {
    let select = html! {
        @if is_home {
            // As for its name.
            input type="hidden" name="owner" value=(fields.owner);
        }
        select id="owner" name="owner" disabled[is_home] aria-describedby="owner-help" {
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
    let help = if is_home {
        "The owner of a home can't change."
    } else {
        "Who can change or delete it."
    };
    field("owner", "Owner", help, select)
}

pub fn readers(fields: &Fields) -> Html {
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

/// A bookmark whose address is a script. It runs on the page being visited, and opens
/// our form, already filled. Here, the browser refuses to run it: it's only made to be
/// dragged.
fn bookmarklet(site_url: &str) -> Html {
    let form = serde_json::Value::from(format!("{site_url}/add?url="));
    let script = format!(
        "javascript:void open({form} + encodeURIComponent(location.href) + \
         '&title=' + encodeURIComponent(document.title), '_blank', 'noopener')"
    );
    html! {
        p.info.bookmarklet {
            "To add the page you are visiting in one click, drag this to your bookmarks bar: "
            a.bubble href=(script) { "Add to catalogue" }
        }
    }
}
