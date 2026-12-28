//! What the forms do. `Editor` checks that the person has the right to do it.
//!
//! After a success, an action returns the address to go to, so that reloading the
//! page doesn't do it again.

use axum::http::StatusCode;
use maud::html;

use super::{
    forms::{self, Fields, Problem, Purpose},
    pages::{self, Page},
};
use crate::{
    editor::{Editor, Error},
    formula::Formula,
    model::{Content, Id, Key, Kind, Name, Object, Person},
    store,
    viewer::Viewer,
};

/// Why nothing was changed.
pub enum Stop {
    Error(Error),
    /// Usually the form again, with an explanation.
    Page(StatusCode, Page),
}

impl<E: Into<Error>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Error(error.into())
    }
}

type Outcome = Result<String, Stop>;

/// Either something to show in the form, or an error that has nothing to do with
/// what was typed.
enum Failure {
    Problem(Problem),
    Error(Error),
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(message) => Self::Problem(message.into()),
            error => Self::Error(error),
        }
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Self::Error(error.into())
    }
}

fn object_page(id: Id) -> String {
    format!("/o/{id}")
}

pub fn add(editor: &Editor, kind: Kind, mut fields: Fields) -> Outcome {
    fields.create |= fields.button == "create";
    if kind == Kind::Bookmark {
        if let Some(id) = fields.button.strip_prefix("use-") {
            let id = id.parse().map_err(|_| Error::NotFound)?;
            return tag(editor, id, &fields);
        }
        if fields.button != "separate"
            && let Ok(url) = fields.url.trim().parse::<url::Url>()
        {
            let existing = editor.viewer.same_address(None, url.as_str())?;
            // First show what else is wrong, while the whole form is there.
            if !existing.is_empty()
                && !matches!(read_tags(editor, &fields), Err(Failure::Problem(_)))
            {
                let page = forms::already_there(&fields, &existing);
                return Err(Stop::Page(StatusCode::CONFLICT, page));
            }
        }
    }
    let problem = match save_new(editor, kind, &fields) {
        Ok(id) => return Ok(object_page(id)),
        Err(Failure::Error(error)) => return Err(error.into()),
        Err(Failure::Problem(problem)) => problem,
    };
    let page = forms::page(
        editor,
        Purpose::New,
        kind,
        &fields,
        Some(&problem),
        html! {},
    );
    Err(Stop::Page(StatusCode::BAD_REQUEST, page))
}

fn save_new(editor: &Editor, kind: Kind, fields: &Fields) -> Result<Id, Failure> {
    // Queries have no field for tags.
    let tags = read_tags(editor, fields)?;
    let object = read_object(editor, kind, fields)?;
    let id = editor.add(&object)?;
    add_tags(editor, tags, id, &object)?;
    Ok(id)
}

/// Shows the results of a query that isn't saved yet.
pub fn preview(editor: &Editor, fields: &Fields) -> Result<Page, Error> {
    let (problem, after) = match editor.viewer.parse(&fields.formula)? {
        Err(error) => (Some(pages::syntax_error(&fields.formula, &error)), html! {}),
        Ok(formula) => {
            let results = pages::answer(editor.viewer, &fields.formula, &formula, 1)?;
            (None, html! { h2 { "Preview" } (results) })
        }
    };
    let problem = problem.map(Problem::Other);
    Ok(forms::page(
        editor,
        Purpose::New,
        Kind::Query,
        fields,
        problem.as_ref(),
        after,
    ))
}

pub fn edit_page(viewer: &Viewer, id: Id) -> Result<Page, Error> {
    let editor = Editor::new(viewer).ok_or(Error::NotFound)?;
    let object = editor.owned(id)?.object;
    let fields = Fields::of_object(viewer, &object)?;
    let kind = object.kind();
    Ok(forms::page(
        &editor,
        Purpose::Edit(id),
        kind,
        &fields,
        None,
        forms::delete(id),
    ))
}

pub fn edit(editor: &Editor, id: Id, fields: &Fields) -> Outcome {
    let old = editor.owned(id)?.object;
    let save = || -> Result<(), Failure> {
        let new = read_object_after(editor, &old, fields)?;
        Ok(editor.replace(id, &new)?)
    };
    match save() {
        Ok(()) => Ok(object_page(id)),
        Err(Failure::Error(error)) => Err(error.into()),
        Err(Failure::Problem(problem)) => {
            let purpose = Purpose::Edit(id);
            let page = forms::page(
                editor,
                purpose,
                old.kind(),
                fields,
                Some(&problem),
                forms::delete(id),
            );
            Err(Stop::Page(StatusCode::BAD_REQUEST, page))
        }
    }
}

pub fn delete(editor: &Editor, id: Id) -> Outcome {
    editor.delete(id)?;
    Ok("/trash".into())
}

pub fn restore(editor: &Editor, id: Id) -> Outcome {
    editor.restore(id)?;
    Ok(object_page(id))
}

/// Adds tags to something that exists.
pub fn tag(editor: &Editor, id: Id, fields: &Fields) -> Outcome {
    let entry = editor.viewer.get(id)?.ok_or(Error::NotFound)?;
    let save = || -> Result<(), Failure> {
        let tags = read_tags(editor, fields)?;
        add_tags(editor, tags, id, &entry.object)
    };
    match save() {
        Ok(()) => Ok(object_page(id)),
        Err(Failure::Error(error)) => Err(error.into()),
        Err(Failure::Problem(problem)) => {
            let page = forms::add_tags_again(&entry, &fields.tags, &problem);
            Err(Stop::Page(StatusCode::BAD_REQUEST, page))
        }
    }
}

pub fn untag(editor: &Editor, id: Id, tag: Id) -> Outcome {
    editor.untag(tag, id)?;
    Ok(object_page(id))
}

/// What was typed as tags.
struct Tags {
    known: Vec<Id>,
    /// Those to create.
    unknown: Vec<(Person, Key)>,
}

/// Unknown tags are an error, unless creating them was accepted.
fn read_tags(editor: &Editor, fields: &Fields) -> Result<Tags, Failure> {
    let viewer = editor.viewer;
    let (mut known, mut unknown, mut words) = (vec![], vec![], vec![]);
    for word in fields.tags.split_whitespace() {
        let name: Name = word.parse().map_err(Problem::from)?;
        if let Some(id) = store::find(viewer.db, &viewer.person, &name)? {
            known.push(id);
            continue;
        }
        let new = (name.owner.unwrap_or(viewer.person.clone()), name.key);
        // It can be written twice.
        if !unknown.contains(&new) {
            unknown.push(new);
            words.push(word.to_owned());
        }
    }
    if !unknown.is_empty() && !fields.create && fields.button != "create" {
        return Err(Problem::UnknownTags(words).into());
    }
    Ok(Tags { known, unknown })
}

/// Those who can see the object can also see the tags that are created for it.
fn add_tags(editor: &Editor, tags: Tags, id: Id, object: &Object) -> Result<(), Failure> {
    let mut all = tags.known;
    for (owner, key) in tags.unknown {
        let mut readers = object.readers.clone();
        readers.push(object.owner.clone());
        readers.retain(|person| *person != owner);
        all.push(editor.add(&Object {
            title: key.to_string(),
            description: String::new(),
            owner,
            readers,
            creator: editor.name.to_owned(),
            created: editor.viewer.today,
            content: Content::Tag { key },
        })?);
    }
    for tag in all {
        editor.tag(tag, id)?;
    }
    Ok(())
}

fn read_object(editor: &Editor, kind: Kind, fields: &Fields) -> Result<Object, Failure> {
    let content = match kind {
        Kind::Bookmark => Content::Bookmark {
            url: (fields.url.trim().parse()).map_err(|_| {
                Problem::from("this address isn't valid; it should look like https://example.org")
            })?,
        },
        Kind::Tag => Content::Tag {
            key: read_key(fields)?,
        },
        Kind::Query => Content::Query {
            formula: read_formula(editor, fields)?,
            key: read_key(fields)?,
            open: fields.open,
        },
    };
    with_content(editor, fields, content)
}

/// The new version of an object, from the form to edit it.
fn read_object_after(editor: &Editor, old: &Object, fields: &Fields) -> Result<Object, Failure> {
    if let Content::Query { formula, .. } = &old.content {
        // If it was left alone, keep it even if it's broken: something that it
        // mentions may be in the trash.
        if editor.viewer.display(formula)?.0 == fields.formula {
            let content = Content::Query {
                formula: formula.clone(),
                key: read_key(fields)?,
                open: fields.open,
            };
            return with_content(editor, fields, content);
        }
    }
    read_object(editor, old.kind(), fields)
}

fn with_content(editor: &Editor, fields: &Fields, content: Content) -> Result<Object, Failure> {
    let owner = fields.owner(editor)?;
    let mut readers = fields.readers()?;
    readers.retain(|person| *person != owner);
    Ok(Object {
        title: fields.title.trim().to_owned(),
        // Browsers send line breaks as \r\n.
        description: fields.description.replace('\r', "").trim().to_owned(),
        owner,
        readers,
        creator: editor.name.to_owned(),
        created: editor.viewer.today,
        content,
    })
}

fn read_key(fields: &Fields) -> Result<Key, Problem> {
    fields.key.trim().parse().map_err(Problem::from)
}

fn read_formula(editor: &Editor, fields: &Fields) -> Result<Formula, Failure> {
    let formula = editor.viewer.parse(&fields.formula)?;
    let shown = |error| Problem::Other(pages::syntax_error(&fields.formula, &error));
    Ok(formula.map_err(shown)?)
}
