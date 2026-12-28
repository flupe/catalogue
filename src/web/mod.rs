//! The web site: which page answers which address. The pages are in `pages.rs`.

pub mod login;
mod pages;
mod sessions;

use std::{
    convert::Infallible,
    sync::{Arc, Mutex, PoisonError},
};

use axum::{
    Router,
    extract::{FromRequestParts, Path, Query},
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use axum_login::{AuthManagerLayerBuilder, AuthSession};
use jiff::ZonedDateTime;
use rusqlite::{Connection, Transaction};
use serde::Deserialize;
use tower_http::csrf::CsrfLayer;
use tower_sessions::{
    Expiry, SessionManagerLayer,
    cookie::{SameSite, time::Duration},
};

use crate::{
    model::{Id, Person},
    viewer::Viewer,
};
use login::Login;
use pages::Page;

/// The database, used by one request at a time. This is enough for a handful of
/// users.
#[derive(Clone, Debug)]
pub struct Database(Arc<Mutex<Connection>>);

impl Database {
    /// Runs `f` in a transaction, which is cancelled if it fails.
    ///
    /// The database blocks while it works, so this happens in a separate thread, to
    /// let the server answer other requests.
    async fn run<T, E>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<rusqlite::Error> + Send + 'static,
    {
        let db = self.0.clone();
        let work = move || {
            // If another request panicked, its transaction was cancelled.
            let mut db = db.lock().unwrap_or_else(PoisonError::into_inner);
            let transaction = db.transaction()?;
            let result = f(&transaction)?;
            transaction.commit()?;
            Ok(result)
        };
        match tokio::task::spawn_blocking(work).await {
            Ok(result) => result,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    }
}

/// What all the requests share.
pub struct Site {
    db: Database,
    /// Who is looking, when they are not logged in.
    default_viewer: Person,
    can_login: bool,
}

/// How people are identified.
#[expect(clippy::large_enum_variant, reason = "there is only one")]
pub enum Access {
    Login(login::Config),
    /// Everyone is this person, without any login.
    Always(Person),
}

pub fn router(db: Connection, access: Access) -> anyhow::Result<Router> {
    let db = Database(Arc::new(Mutex::new(db)));
    let mut router = Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/o/{id}", get(object))
        .route("/style.css", get(style))
        .fallback(not_found);
    let (default_viewer, can_login) = match access {
        Access::Always(person) => (person, false),
        Access::Login(config) => {
            let sessions = SessionManagerLayer::new(sessions::Sessions(db.clone()))
                .with_name("session")
                .with_expiry(Expiry::OnInactivity(Duration::days(7)))
                // "Strict" would hide the cookie when coming back from the provider.
                .with_same_site(SameSite::Lax)
                .with_secure(config.url.scheme() == "https");
            let login = Login::new(config, db.clone())?;
            router = router
                .merge(login::routes())
                .layer(AuthManagerLayerBuilder::new(login, sessions).build());
            (Person::Public, true)
        }
    };
    let site = Site {
        db,
        default_viewer,
        can_login,
    };
    Ok(router
        // Refuses the forms sent from other sites.
        .layer(CsrfLayer::new())
        .layer(middleware::map_response(add_headers))
        .with_state(Arc::new(site)))
}

/// Someone who asks for a page.
pub struct Visitor {
    site: Arc<Site>,
    person: Person,
    /// Address of the page, to come back to it after a login.
    address: String,
}

impl FromRequestParts<Arc<Site>> for Visitor {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        site: &Arc<Site>,
    ) -> Result<Self, Self::Rejection> {
        // It's only there if a login is possible.
        let user = match parts.extensions.get::<AuthSession<Login>>() {
            Some(session) => session.user().await,
            None => None,
        };
        Ok(Self {
            site: site.clone(),
            person: user.map_or(site.default_viewer.clone(), |user| Person::User(user.name)),
            address: parts.uri.to_string(),
        })
    }
}

impl Visitor {
    /// Answers with a page, made from what this person can see. `None` if it doesn't
    /// exist, or if they can't see it: we never say which.
    async fn show(
        &self,
        page: impl FnOnce(&Viewer) -> rusqlite::Result<Option<Page>> + Send + 'static,
    ) -> Response {
        let person = self.person.clone();
        let work = move |db: &Transaction| {
            let viewer = Viewer::new(db, person, ZonedDateTime::now().date())?;
            page(&viewer)
        };
        match self.site.db.run(work).await {
            Ok(Some(page)) => page.render(self).into_response(),
            Ok(None) => self.message(
                StatusCode::NOT_FOUND,
                "This page doesn't exist, or you can't see it.",
            ),
            Err(error) => {
                tracing::error!("database: {error}");
                self.message(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong. The details are in the log of the server.",
                )
            }
        }
    }

    fn message(&self, status: StatusCode, text: &str) -> Response {
        (status, Page::message(text).render(self)).into_response()
    }
}

/// Part of a long list, starting from 1.
#[derive(Deserialize)]
struct PageNumber {
    page: Option<usize>,
}

#[derive(Deserialize)]
struct SearchText {
    #[serde(default)]
    q: String,
}

async fn home(visitor: Visitor) -> Response {
    visitor.show(|viewer| pages::home(viewer).map(Some)).await
}

async fn object(
    visitor: Visitor,
    Path(id): Path<Id>,
    Query(PageNumber { page }): Query<PageNumber>,
) -> Response {
    let page = page.unwrap_or(1);
    visitor
        .show(move |viewer| {
            let entry = viewer.get(id)?;
            entry.map(|e| pages::object(viewer, &e, page)).transpose()
        })
        .await
}

async fn search(
    visitor: Visitor,
    Query(SearchText { q }): Query<SearchText>,
    Query(PageNumber { page }): Query<PageNumber>,
) -> Response {
    let page = page.unwrap_or(1);
    visitor
        .show(move |viewer| pages::search(viewer, &q, page).map(Some))
        .await
}

async fn not_found(visitor: Visitor) -> Response {
    visitor.show(|_| Ok(None)).await
}

async fn style() -> impl IntoResponse {
    let css = include_str!("../../static/style.css");
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css)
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
