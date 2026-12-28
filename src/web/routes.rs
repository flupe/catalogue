//! What answers each address.

use std::sync::Arc;

use axum::{
    Router,
    extract::{Form, Path, Query},
    response::Response,
    routing::{MethodRouter, get, post},
};
use serde::Deserialize;

use super::{
    Site, actions,
    files::{APP, STYLE, TREE, TREE_WIDTH},
    forms::{Button, Fields, ObjectForm, Purpose},
    pages,
    place::Place,
    visitor::Visitor,
};
use crate::{
    error::Error,
    model::{Id, Key, Kind},
};

pub fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/add", adding(Kind::Bookmark))
        .route("/add/tag", adding(Kind::Tag))
        .route("/add/query", adding(Kind::Query))
        .route("/not-filed", get(not_filed))
        .route("/trash", get(trash))
        .route("/o/{id}", get(object))
        .route("/o/{id}/edit", get(edit_form).post(edit))
        .route("/o/{id}/tag", post(tag))
        .route("/o/{id}/untag", post(untag))
        .route("/o/{id}/delete", post(delete))
        .route("/o/{id}/restore", post(restore))
        .route(STYLE.path, get(async || STYLE.answer()))
        .route(APP.path, get(async || APP.answer()))
        .route(TREE.path, get(async || TREE.answer()))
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
    /// On a tag or query: only the bookmarks directly inside.
    direct: bool,
}

async fn home(visitor: Visitor) -> Response {
    visitor.show(pages::home).await
}

async fn object(
    visitor: Visitor,
    place: Place,
    Query(Parameters { page, direct, .. }): Query<Parameters>,
) -> Response {
    visitor
        .show(move |viewer| {
            let entry = viewer.get(place.id)?.ok_or(Error::NotFound)?;
            pages::object(viewer, &entry, &place, direct, page)
        })
        .await
}

/// Not for anonymous visitors: anyone could keep the server busy with slow formulas.
async fn search(
    visitor: Visitor,
    Query(Parameters { q, page, .. }): Query<Parameters>,
) -> Response {
    visitor
        .show_to_user(move |editor| pages::search(editor.viewer, &q, page))
        .await
}

async fn not_filed(
    visitor: Visitor,
    Query(Parameters { page, .. }): Query<Parameters>,
) -> Response {
    visitor
        .show_to_user(move |editor| pages::not_filed(editor.viewer, page))
        .await
}

async fn trash(visitor: Visitor) -> Response {
    visitor.show_to_user(pages::trash).await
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
                // Bookmarks rather go in a more precise tag.
                let suggest_home = kind != Kind::Bookmark && fields.tags.is_empty();
                if suggest_home && editor.viewer.own_home()?.is_some() {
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
                .show_to_user(move |editor| actions::preview(editor, &fields))
                .await
        } else {
            visitor
                .change(move |editor| actions::add(editor, kind, &fields))
                .await
        }
    };
    get(form).post(add)
}

async fn edit_form(visitor: Visitor, place: Place) -> Response {
    visitor
        .show_to_user(move |editor| {
            let object = editor.owned(place.id)?.object;
            let fields = Fields::of_object(editor.viewer, &object)?;
            Ok(
                ObjectForm::new(Purpose::edit(&place, &object), object.kind(), &fields)
                    .page(editor),
            )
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

async fn delete(visitor: Visitor, Path(id): Path<Id>) -> Response {
    visitor
        .change(move |editor| actions::delete(editor, id))
        .await
}

async fn restore(visitor: Visitor, Path(id): Path<Id>) -> Response {
    visitor
        .change(move |editor| actions::restore(editor, id))
        .await
}
