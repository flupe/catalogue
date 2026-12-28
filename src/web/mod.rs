//! The web site: which page answers which address. The pages are in `pages.rs`.

mod pages;

use std::sync::{Arc, Mutex, PoisonError};

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use jiff::ZonedDateTime;
use maud::Html;
use rusqlite::Connection;
use serde::Deserialize;

use crate::{
    model::{Id, Person},
    viewer::Viewer,
};

/// What all the requests share.
pub struct Site {
    /// Used by one request at a time. This is enough for a handful of users.
    db: Mutex<Connection>,
    /// Who is looking, until there is a login.
    viewer: Person,
}

/// Why there is no page to show.
enum Error {
    /// It doesn't exist, or the person can't see it. We never say which.
    NotFound,
    Database(rusqlite::Error),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, text) = match self {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "This page doesn't exist, or you can't see it.",
            ),
            Self::Database(error) => {
                tracing::error!("database: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong. The details are in the log of the server.",
                )
            }
        };
        (status, pages::message(text)).into_response()
    }
}

pub fn router(db: Connection, viewer: Person) -> Router {
    let site = Site {
        db: Mutex::new(db),
        viewer,
    };
    Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/o/{id}", get(object))
        .route("/style.css", get(style))
        .fallback(async || Error::NotFound)
        .layer(middleware::map_response(add_headers))
        .with_state(Arc::new(site))
}

/// The page of a long list, starting from 1.
#[derive(Deserialize)]
struct Page {
    page: Option<usize>,
}

#[derive(Deserialize)]
struct SearchText {
    #[serde(default)]
    q: String,
}

async fn home(State(site): State<Arc<Site>>) -> Result<Html, Error> {
    show(site, |viewer| Ok(pages::home(viewer)?)).await
}

async fn object(
    State(site): State<Arc<Site>>,
    Path(id): Path<Id>,
    Query(Page { page }): Query<Page>,
) -> Result<Html, Error> {
    show(site, move |viewer| {
        let entry = viewer.get(id)?.ok_or(Error::NotFound)?;
        Ok(pages::object(viewer, &entry, page.unwrap_or(1))?)
    })
    .await
}

async fn search(
    State(site): State<Arc<Site>>,
    Query(SearchText { q }): Query<SearchText>,
    Query(Page { page }): Query<Page>,
) -> Result<Html, Error> {
    show(site, move |viewer| {
        Ok(pages::search(viewer, &q, page.unwrap_or(1))?)
    })
    .await
}

async fn style() -> impl IntoResponse {
    let css = include_str!("../../static/style.css");
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css)
}

/// Makes a page from what the current person can see.
///
/// The database blocks while it works, so this happens in a separate thread, to
/// let the server answer other requests.
async fn show(
    site: Arc<Site>,
    page: impl FnOnce(&Viewer) -> Result<Html, Error> + Send + 'static,
) -> Result<Html, Error> {
    let work = move || {
        // If another request panicked, its transaction was cancelled.
        let mut db = site.db.lock().unwrap_or_else(PoisonError::into_inner);
        let transaction = db.transaction()?;
        let viewer = Viewer::new(
            &transaction,
            site.viewer.clone(),
            ZonedDateTime::now().date(),
        )?;
        page(&viewer)
    };
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}

/// Limits what a page can do, in case a user manages to write HTML in one.
async fn add_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; form-action 'self'; \
             base-uri 'none'; frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
        // Pages depend on who is looking.
        (header::CACHE_CONTROL, "private, no-cache"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
