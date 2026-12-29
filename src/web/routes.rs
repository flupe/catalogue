//! What answers each address.

use std::sync::Arc;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Form, Multipart, Path, Query},
    response::Response,
    routing::{MethodRouter, get, post},
};
use serde::Deserialize;

use super::{
    Site, actions,
    files::{APP, STYLE, THEME, TREE, TREE_WIDTH},
    forms::{self, Button, Fields, ImportForm, ObjectForm, Purpose, Settings},
    pages,
    place::Place,
    visitor::Visitor,
};
use crate::{
    error::Error,
    import,
    model::{Id, Key, Kind},
};

/// How many bytes a file of bookmarks can have. The icons of the sites are in it, so it
/// can be large.
const MAX_IMPORT: usize = 100 << 20;

pub fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/add", adding(Kind::Bookmark))
        .route("/add/tag", adding(Kind::Tag))
        .route("/add/query", adding(Kind::Query))
        .route(
            "/import",
            get(import_form)
                .post(import_file)
                .layer(DefaultBodyLimit::max(MAX_IMPORT)),
        )
        .route(
            "/import/save",
            post(save_import).layer(DefaultBodyLimit::max(MAX_IMPORT)),
        )
        .route("/trash", get(trash))
        .route("/trash/empty", post(empty_trash))
        .route("/settings", get(settings).post(save_settings))
        .route("/o/{id}", get(object))
        .route("/o/{id}/edit", get(edit_form).post(edit))
        .route("/o/{id}/tag", post(tag))
        .route("/o/{id}/untag", post(untag))
        .route("/o/{id}/delete", post(delete))
        .route("/o/{id}/restore", post(restore))
        .route(STYLE.path, get(async || STYLE.answer()))
        .route(APP.path, get(async || APP.answer()))
        .route(TREE.path, get(async || TREE.answer()))
        .route(THEME.path, get(async || THEME.answer()))
        .route(TREE_WIDTH.path, get(async || TREE_WIDTH.answer()))
        .fallback(no_page)
}

/// What can follow the `?` in the address of a page.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Parameters {
    /// The text of a search.
    q: String,
    /// Part of a long list, from 1. It's 0 if it's missing, which shows the first.
    page: usize,
    /// On a tag: only the bookmarks directly inside.
    direct: bool,
}

async fn home(visitor: Visitor) -> Response {
    visitor.show(|viewer| Ok(pages::home(viewer))).await
}

async fn object(
    visitor: Visitor,
    place: Place,
    Query(Parameters { page, direct, .. }): Query<Parameters>,
) -> Response {
    visitor
        .show(move |viewer| {
            let entry = viewer.get(place.id).ok_or(Error::NotFound)?;
            pages::object(viewer, entry, &place, direct, page)
        })
        .await
}

/// Not for anonymous visitors: anyone could keep the server busy with slow formulas.
async fn search(
    visitor: Visitor,
    Query(Parameters { q, page, .. }): Query<Parameters>,
) -> Response {
    visitor
        .show_to_user(move |editor| Ok(pages::search(editor.viewer, &q, page)))
        .await
}

async fn trash(visitor: Visitor) -> Response {
    visitor
        .show_to_user(|editor| Ok(pages::trash(editor)))
        .await
}

#[derive(Deserialize)]
struct EmptyTrash {
    /// Separated by spaces.
    ids: String,
}

async fn empty_trash(visitor: Visitor, Form(EmptyTrash { ids }): Form<EmptyTrash>) -> Response {
    let ids: Vec<Id> = ids.split(' ').filter_map(|id| id.parse().ok()).collect();
    visitor
        .change(move |editor| actions::empty_trash(editor, &ids))
        .await
}

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    back: String,
}

async fn settings(visitor: Visitor, Query(Back { back }): Query<Back>) -> Response {
    visitor
        .show_to_user(|editor| Ok(Settings::of(editor.viewer, back)?.page(None)))
        .await
}

async fn save_settings(visitor: Visitor, Form(settings): Form<Settings>) -> Response {
    visitor
        .change(move |editor| actions::save_settings(editor, &settings))
        .await
}

async fn no_page(visitor: Visitor) -> Response {
    visitor.failed(&Error::NotFound)
}

/// The form to add something, and what it does.
fn adding(kind: Kind) -> MethodRouter<Arc<Site>> {
    let form = async move |visitor: Visitor, Query(mut fields): Query<Fields>| {
        let site_url = visitor.site_url.clone();
        visitor
            .show_to_user(move |editor| {
                // From the page of a tag, which may be private.
                let tag = fields.tags.parse().ok();
                let tag = tag.and_then(|name| editor.viewer.find(&name));
                if let Some(tag) = tag.and_then(|id| editor.viewer.get(id)) {
                    fields.see_like(&tag.object, &editor.viewer.person);
                }
                // Bookmarks rather go in a more precise tag.
                let suggest_home = kind != Kind::Bookmark && fields.tags.is_empty();
                if suggest_home && editor.viewer.own_home().is_some() {
                    fields.tags = Key::home().to_string();
                }
                Ok(ObjectForm::new(Purpose::New, kind, &fields)
                    .with_bookmarklet(site_url)
                    .page(editor))
            })
            .await
    };
    let add = async move |visitor: Visitor, Form(fields): Form<Fields>| {
        if fields.button == Button::Preview {
            visitor
                .show_to_user(move |editor| Ok(actions::preview(editor, &fields)))
                .await
        } else {
            visitor
                .change(move |editor| actions::add(editor, kind, &fields))
                .await
        }
    };
    get(form).post(add)
}

async fn import_form(visitor: Visitor) -> Response {
    visitor.show_to_user(|_| Ok(forms::import_file(None))).await
}

/// Shows what is in the file, without saving anything.
async fn import_file(visitor: Visitor, mut form: Multipart) -> Response {
    // Don't receive large files from anyone.
    if !visitor.is_user() {
        return import_form(visitor).await;
    }
    let file = match form.next_field().await {
        Ok(Some(field)) => field.bytes().await,
        Ok(None) => Ok(Default::default()),
        Err(error) => Err(error),
    };
    visitor
        .show_to_user(move |editor| {
            let Ok(file) = file else {
                let problem = "This file couldn't be received. It may be too large.";
                return Ok(forms::import_file(Some(problem)));
            };
            let found = import::read(&String::from_utf8_lossy(&file));
            if found.is_empty() {
                let problem = "There is no bookmark in this file. It should be the HTML file that \
                               a browser exports.";
                return Ok(forms::import_file(Some(problem)));
            }
            ImportForm::new(&found).page(editor, None)
        })
        .await
}

async fn save_import(visitor: Visitor, Form(form): Form<ImportForm>) -> Response {
    visitor
        .change(move |editor| actions::import(editor, &form))
        .await
}

async fn edit_form(visitor: Visitor, place: Place) -> Response {
    visitor
        .show_to_user(move |editor| {
            let entry = editor.owned(place.id)?;
            let fields = Fields::of_entry(editor.viewer, entry)?;
            let object = &entry.object;
            Ok(ObjectForm::new(Purpose::edit(&place, object), object.kind(), &fields).page(editor))
        })
        .await
}

async fn edit(visitor: Visitor, place: Place, Form(fields): Form<Fields>) -> Response {
    visitor
        .change(move |editor| actions::edit(editor, &place, &fields))
        .await
}

async fn tag(visitor: Visitor, place: Place, Form(fields): Form<Fields>) -> Response {
    visitor
        .change(move |editor| actions::tag(editor, &place, &fields))
        .await
}

#[derive(Deserialize)]
struct Untag {
    tag: Id,
}

async fn untag(visitor: Visitor, place: Place, Form(Untag { tag }): Form<Untag>) -> Response {
    visitor
        .change(move |editor| actions::untag(editor, &place, tag))
        .await
}

async fn delete(visitor: Visitor, place: Place) -> Response {
    visitor
        .change(move |editor| actions::delete(editor, &place))
        .await
}

async fn restore(visitor: Visitor, Path(id): Path<Id>) -> Response {
    visitor
        .change(move |editor| actions::restore(editor, id))
        .await
}
