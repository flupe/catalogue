//! What the forms do. `Editor` checks that the person has the right to do it.
//!
//! After a success, an action returns the address to go to, so that reloading the
//! page doesn't do it again.

use axum::http::StatusCode;

use super::{
    address,
    forms::{
        self, Button, Failure, Fields, ImportForm, ObjectForm, Problem, Purpose, Settings, Tags,
    },
    pages::{self, Page},
    place::Place,
};
use crate::{
    editor::Editor,
    error::{Error, Result},
    model::{Id, Kind, Object},
    store::Entry,
};

/// Why nothing was changed.
pub enum Stop {
    Error(Error),
    /// Usually the form again, with an explanation.
    Page(StatusCode, Box<Page>),
}

impl<E: Into<Error>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Error(error.into())
    }
}

type Outcome = std::result::Result<String, Stop>;

/// Goes to the object that was changed, or shows the form again.
fn finish(
    changed: std::result::Result<Place, Failure>,
    form: impl FnOnce(Problem) -> Page,
) -> Outcome {
    match changed {
        Ok(place) => Ok(address::object(&place)),
        Err(Failure::Error(error)) => Err(Stop::Error(error)),
        Err(Failure::Problem(problem)) => {
            Err(Stop::Page(StatusCode::BAD_REQUEST, Box::new(form(problem))))
        }
    }
}

pub fn add(editor: &Editor, kind: Kind, fields: &Fields) -> Outcome {
    if let Button::AddTagsTo(id) = fields.button {
        return tag(editor, &id.into(), fields);
    }
    if fields.button != Button::Separate {
        let existing = already_there(editor, fields)?;
        if !existing.is_empty() {
            let page = forms::already_there(editor.viewer, fields, &existing);
            return Err(Stop::Page(StatusCode::CONFLICT, Box::new(page)));
        }
    }
    let save = || {
        let tags = Tags::read(editor, fields)?;
        let object = fields.new_object(editor, kind)?;
        let id = editor.add(&object, &fields.description())?;
        add_tags(editor, tags, id, &object)?;
        Ok(id.into())
    };
    finish(save(), |problem| {
        let form = ObjectForm::new(Purpose::New, kind, fields);
        form.with_problem(problem).page(editor)
    })
}

/// The bookmarks that already have this address. Other objects have none.
fn already_there<'a>(editor: &Editor<'a>, fields: &Fields) -> Result<Vec<&'a Entry>> {
    let Ok(url) = fields.url() else {
        return Ok(vec![]);
    };
    match Tags::read(editor, fields) {
        // First show what is wrong, while the whole form is there.
        Err(Failure::Problem(_)) => Ok(vec![]),
        Err(Failure::Error(error)) => Err(error),
        Ok(_) => Ok(editor.viewer.at_address(&url)),
    }
}

/// Shows the results of a query that isn't saved yet.
pub fn preview(editor: &Editor, fields: &Fields) -> Page {
    let form = ObjectForm::new(Purpose::New, Kind::Query, fields);
    let form = match editor.viewer.parse(&fields.formula) {
        Err(error) => form.with_problem(Problem::syntax(&fields.formula, &error)),
        Ok(formula) => {
            form.with_preview(pages::answer(editor.viewer, &fields.formula, &formula, 1))
        }
    };
    form.page(editor)
}

pub fn edit(editor: &Editor, place: &Place, fields: &Fields) -> Outcome {
    let current = editor.owned(place.id)?;
    let old = &current.object;
    if fields.version != current.version {
        let current = Fields::of_entry(editor.viewer, current)?;
        let differences = fields.differences(&current);
        // Saving again then replaces what the form has just shown.
        let fields = Fields {
            version: current.version,
            ..fields.clone()
        };
        let form = ObjectForm::new(Purpose::edit(place, old), old.kind(), &fields);
        let page = form
            .with_problem(Problem::changed(&differences))
            .page(editor);
        return Err(Stop::Page(StatusCode::CONFLICT, Box::new(page)));
    }
    let save = || {
        let mut tags = Tags::read(editor, fields)?;
        let new = fields.edited_object(editor, old)?;
        editor.replace(place.id, current.version, &new, &fields.description())?;
        for tag in editor.viewer.tags_of(place.id) {
            let is_kept = tags.known.contains(&tag.id);
            if !is_kept && fields.had_tag(tag.id) && editor.viewer.can_change(&tag.object) {
                editor.untag(tag.id, place.id)?;
            }
            // Those that are already there may belong to someone else.
            tags.known.retain(|id| *id != tag.id);
        }
        add_tags(editor, tags, place.id, &new)?;
        Ok(place.clone())
    };
    finish(save(), |problem| {
        let form = ObjectForm::new(Purpose::edit(place, old), old.kind(), fields);
        form.with_problem(problem).page(editor)
    })
}

/// Goes to the tag that contains the bookmarks.
pub fn import(editor: &Editor, form: &ImportForm) -> Outcome {
    match form.save(editor) {
        Ok(tag) => Ok(address::object(&tag.into())),
        Err(Failure::Error(error)) => Err(Stop::Error(error)),
        Err(Failure::Problem(problem)) => {
            let page = form.page(editor, Some(&problem))?;
            Err(Stop::Page(StatusCode::BAD_REQUEST, Box::new(page)))
        }
    }
}

/// Goes back to the parent in the path, or else to the trash.
pub fn delete(editor: &Editor, place: &Place) -> Outcome {
    editor.delete(place.id)?;
    let parent = place.via.ids().last();
    // It may have been deleted or hidden since the page was opened.
    let parent = parent.filter(|id| editor.viewer.get(**id).is_some());
    Ok(parent.map_or("/trash".to_owned(), |id| {
        address::object(&Place {
            id: *id,
            via: place.via.back_to(*id),
        })
    }))
}

pub fn restore(editor: &Editor, id: Id) -> Outcome {
    editor.restore(id)?;
    Ok(address::object(&id.into()))
}

pub fn empty_trash(editor: &Editor, ids: &[Id]) -> Outcome {
    editor.empty_trash(ids)?;
    Ok("/trash".to_owned())
}

/// Goes back to the page where the settings were opened.
pub fn save_settings(editor: &Editor, settings: &Settings) -> Outcome {
    match settings.save(editor) {
        Ok(()) => Ok(address::local(&settings.back)),
        Err(Failure::Error(error)) => Err(Stop::Error(error)),
        Err(Failure::Problem(problem)) => {
            let page = settings.page(Some(&problem));
            Err(Stop::Page(StatusCode::BAD_REQUEST, Box::new(page)))
        }
    }
}

/// Adds tags to something that exists.
pub fn tag(editor: &Editor, place: &Place, fields: &Fields) -> Outcome {
    let entry = editor.viewer.get(place.id).ok_or(Error::NotFound)?;
    let save = || {
        add_tags(editor, Tags::read(editor, fields)?, place.id, &entry.object)?;
        Ok(place.clone())
    };
    finish(save(), |problem| {
        forms::add_tags_again(entry, place, &fields.tags, &problem)
    })
}

pub fn untag(editor: &Editor, place: &Place, tag: Id) -> Outcome {
    editor.untag(tag, place.id)?;
    Ok(address::object(place))
}

/// Adds these tags to an object, after creating those that don't exist.
fn add_tags(editor: &Editor, tags: Tags, id: Id, object: &Object) -> Result<()> {
    for tag in tags.known {
        editor.tag(tag, id)?;
    }
    for (owner, key) in tags.unknown {
        let tag = editor.add(&editor.tag_for(object, owner, key), "")?;
        editor.tag(tag, id)?;
    }
    Ok(())
}
