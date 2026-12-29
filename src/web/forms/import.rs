//! Adding the bookmarks of a browser, in two steps: choosing the file, then what to
//! do with what it contains.

use std::collections::BTreeSet;

use maud::{Html, html};
use serde::Deserialize;

use super::{
    Failure, Fields, Problem, See, Tags,
    inputs::{default_button, field, message, tags},
    object::readers,
};
use crate::{
    editor::Editor,
    error::Result,
    import::{self, Found, Import},
    model::{Content, Id, Object},
    web::pages::Page,
};

/// The first step. There is a `problem` if the last file was not the right one.
pub fn import_file(problem: Option<&str>) -> Page {
    let problem = problem.map(|text| Problem::Other(html! { (text) }));
    let contents = html! {
        h1 { "Import bookmarks" }
        p {
            "Every browser can export its bookmarks to a file. In Firefox: Bookmarks, Manage \
             bookmarks, Import and Backup, Export Bookmarks to HTML. In Chrome: Bookmarks and \
             lists, Bookmark manager, then Export bookmarks in its menu."
        }
        (message(problem.as_ref()))
        form.fields action="/import" method="post" enctype="multipart/form-data" {
            (field("file", "File", "Nothing is saved yet: you will first see what it contains.", html! {
                input id="file" name="file" type="file" accept=".html,.htm,text/html" required
                    aria-describedby="file-help";
            }))
            div.actions { button.main { "Continue" } }
        }
    };
    Page::new("Import bookmarks", contents).without_tree()
}

/// The second step.
#[derive(Deserialize)]
pub struct ImportForm {
    /// What was in the file, in JSON, since it isn't sent again.
    found: String,
    /// Do folders become tags?
    #[serde(default)]
    folders: bool,
    #[serde(default)]
    tags: String,
    see: See,
    #[serde(default)]
    people: String,
}

impl ImportForm {
    pub fn new(found: &[Found]) -> Self {
        Self {
            found: serde_json::to_string(found).expect("texts and dates can always be written"),
            folders: true,
            tags: "imported".to_owned(),
            see: See::Owner,
            people: String::new(),
        }
    }

    pub fn page(&self, editor: &Editor, problem: Option<&Problem>) -> Result<Page> {
        let found = self.found().unwrap_or_default();
        let fields = self.fields();
        let contents = html! {
            h1 { "Import bookmarks" }
            (summary(editor, &found)?)
            (message(problem))
            form.fields action="/import/save" method="post" {
                (default_button())
                input type="hidden" name="found" value=(self.found);
                (tags("Tags that will contain everything, separated by commas. Those that \
                    don't exist are created, in your home.", &self.tags, problem))
                div.field {
                    label {
                        input type="checkbox" name="folders" value="true" checked[self.folders]
                            aria-describedby="folders-help";
                        " Make tags from their folders and tags"
                    }
                    p.help id="folders-help" { "If you already have a tag with the same name, it's used." }
                }
                (readers(&fields))
                div.actions {
                    button.main { "Import" }
                    a href="/import" { "Choose another file" }
                }
            }
        };
        Ok(Page::new("Import bookmarks", contents).without_tree())
    }

    /// Imports the bookmarks, and returns the first tag that contains them.
    pub fn save(&self, editor: &Editor) -> std::result::Result<Id, Failure> {
        let found = self
            .found()
            .map_err(|_| Problem::new("the file must be sent again"))?;
        let fields = self.fields();
        let readers = fields.readers()?;
        let Tags { known, unknown } = Tags::read(editor, &fields)?;
        let mut inside = known;
        for (owner, key) in unknown {
            let is_own = owner == editor.viewer.person;
            let tag = Object {
                title: key.to_string(),
                owner,
                readers: readers.clone(),
                creator: editor.name.to_owned(),
                created: editor.viewer.today,
                content: Content::Tag { key },
            };
            let id = editor.add(&tag, "")?;
            if is_own && let Some(home) = editor.viewer.own_home() {
                editor.tag(home, id)?;
            }
            inside.push(id);
        }
        let Some(&first) = inside.first() else {
            return Err(Problem::new("choose at least one tag, to find them again").into());
        };
        Import::new(editor, inside, readers).add(&found, self.folders)?;
        Ok(first)
    }

    fn found(&self) -> serde_json::Result<Vec<Found>> {
        serde_json::from_str(&self.found)
    }

    /// To read them as in the other forms.
    fn fields(&self) -> Fields {
        Fields {
            tags: self.tags.clone(),
            see: self.see,
            people: self.people.clone(),
            create: true,
            ..Fields::default()
        }
    }
}

/// What is in the file.
fn summary(editor: &Editor, found: &[Found]) -> Result<Html> {
    let mut urls = BTreeSet::new();
    let (mut ignored, mut known) = (0, 0);
    for bookmark in found {
        match import::web_address(bookmark) {
            None => ignored += 1,
            Some(url) => {
                if !urls.contains(&url) {
                    known += usize::from(!editor.viewer.at_address(&url).is_empty());
                    urls.insert(url);
                }
            }
        }
    }
    let folders: BTreeSet<_> = found.iter().map(|f| &f.folders).collect();
    let folders = folders.iter().filter(|path| !path.is_empty()).count();
    Ok(html! {
        p { "In this file:" }
        ul {
            li { "Web pages: " (urls.len()) }
            li { "Folders that contain some: " (folders) }
            @if known > 0 { li { "Already here: " (known) ". These will only be tagged." } }
            @if ignored > 0 {
                li { "Ignored: " (ignored) ". These are scripts, or pages of the browser." }
            }
        }
    })
}
