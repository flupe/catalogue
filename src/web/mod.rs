//! The web site: which page answers which address. The pages are in `pages.rs`.

mod actions;
mod forms;
pub mod login;
mod pages;
mod suggestions;

use std::{convert::Infallible, sync::Arc};

use axum::{
    Router,
    extract::{Form, FromRequestParts, Path, Query},
    http::{HeaderValue, Method, StatusCode, header, request::Parts},
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{MethodRouter, get, post},
};
use axum_login::{AuthManagerLayerBuilder, AuthSession};
use jiff::ZonedDateTime;
use maud::{Html, html};
use rusqlite::{Transaction, TransactionBehavior};
use serde::Deserialize;
use tower_http::csrf::CsrfLayer;
use tower_sessions::{
    ExpiredDeletion, Expiry, SessionManagerLayer,
    cookie::{SameSite, time::Duration},
};
use tower_sessions_rusqlite_store::{RusqliteStore, tokio_rusqlite};

use crate::{
    editor::{Editor, Error},
    model::{Id, Kind, Person},
    store::Pool,
    viewer::Viewer,
};
use actions::Stop;
use forms::{Fields, Purpose};
use login::Login;
use pages::{Header, Page};
use suggestions::Suggestions;

/// The database. Requests can read it at the same time, but SQLite only lets one
/// write at a time.
#[derive(Clone, Debug)]
pub struct Database(Pool);

impl Database {
    /// Runs `f` with everything in the same state.
    async fn read<T, E>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<rusqlite::Error> + From<r2d2::Error> + Send + 'static,
    {
        self.run(TransactionBehavior::Deferred, f).await
    }

    /// Runs `f`, and cancels all its changes if it fails.
    async fn write<T, E>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<rusqlite::Error> + From<r2d2::Error> + Send + 'static,
    {
        // Waits for the other writes from the start, rather than failing in the middle.
        self.run(TransactionBehavior::Immediate, f).await
    }

    /// The database blocks while it works, so this happens in a separate thread, to
    /// let the server answer other requests.
    async fn run<T, E>(
        &self,
        behavior: TransactionBehavior,
        f: impl FnOnce(&Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<rusqlite::Error> + From<r2d2::Error> + Send + 'static,
    {
        let db = self.0.clone();
        let work = move || {
            // Waits if they are all in use.
            let mut db = db.get()?;
            let transaction = db.transaction_with_behavior(behavior)?;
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

/// `file` is the one of the database, where the sessions are kept too. Without it,
/// they are only kept until the server stops.
pub async fn router(
    db: Pool,
    file: Option<&std::path::Path>,
    access: Access,
) -> anyhow::Result<Router> {
    let db = Database(db);
    let mut router = Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/add", adding(Kind::Bookmark))
        .route("/add/tag", adding(Kind::Tag))
        .route("/add/query", adding(Kind::Query))
        .route("/trash", get(trash))
        .route("/o/{id}", get(object))
        .route("/o/{id}/edit", get(edit_page).post(edit))
        .route("/o/{id}/tag", post(tag))
        .route("/o/{id}/untag", post(untag))
        .route("/o/{id}/delete", post(delete))
        .route("/o/{id}/restore", post(restore))
        .route("/style.css", get(style))
        .route("/app.js", get(script))
        .fallback(not_found);
    let (default_viewer, can_login) = match access {
        Access::Always(person) => (person, false),
        Access::Login(config) => {
            let sessions = SessionManagerLayer::new(open_sessions(file).await?)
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

async fn open_sessions(file: Option<&std::path::Path>) -> anyhow::Result<RusqliteStore> {
    let connection = match file {
        Some(file) => tokio_rusqlite::Connection::open(file).await?,
        None => tokio_rusqlite::Connection::open_in_memory().await?,
    };
    let sessions = RusqliteStore::new(connection);
    sessions.migrate().await?;
    // Expired sessions are ignored anyway: this only frees some space.
    sessions.delete_expired().await?;
    Ok(sessions)
}

/// Someone who asks for a page.
pub struct Visitor {
    site: Arc<Site>,
    header: Header,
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
        // Other methods change something, and can't be repeated by going back there.
        let address = match parts.method {
            Method::GET => parts.uri.to_string(),
            _ => "/".to_owned(),
        };
        Ok(Self {
            site: site.clone(),
            header: Header {
                person: user.map_or(site.default_viewer.clone(), |user| Person::User(user.name)),
                can_login: site.can_login,
                address,
            },
        })
    }
}

impl Visitor {
    /// Answers with a page, made from what this person can see.
    async fn show(
        &self,
        page: impl FnOnce(&Viewer) -> Result<Page, Error> + Send + 'static,
    ) -> Response {
        let header = self.header.clone();
        let work = move |db: &Transaction| {
            let viewer = Viewer::new(db, header.person.clone(), ZonedDateTime::now().date())?;
            let suggestions = Suggestions::new(&viewer)?;
            Ok(page(&viewer)?.render(&header, Some(&suggestions)))
        };
        match self.site.db.read(work).await {
            Ok(html) => html.into_response(),
            Err(error) => self.failed(&error),
        }
    }

    /// The same, for a page that is only useful to someone who is logged in.
    async fn show_to_user(
        &self,
        page: impl FnOnce(&Viewer) -> Result<Page, Error> + Send + 'static,
    ) -> Response {
        match self.header.person {
            Person::User(_) => self.show(page).await,
            _ if self.site.can_login => {
                Redirect::to(&pages::login_address(&self.header.address)).into_response()
            }
            _ => self.failed(&Error::NotFound),
        }
    }

    /// Changes something, then goes to the address that `action` returns. If it
    /// doesn't, nothing is changed.
    async fn change(
        &self,
        action: impl FnOnce(&Editor) -> Result<String, Stop> + Send + 'static,
    ) -> Response {
        let header = self.header.clone();
        let work = move |db: &Transaction| -> Result<String, Refusal> {
            let viewer = Viewer::new(db, header.person.clone(), ZonedDateTime::now().date())?;
            let editor = Editor::new(&viewer).ok_or(Refusal::NotLoggedIn)?;
            action(&editor).map_err(|stop| match stop {
                Stop::Error(error) => Refusal::Error(error),
                Stop::Page(status, page) => {
                    let suggestions = Suggestions::new(&viewer).ok();
                    Refusal::Page(status, page.render(&header, suggestions.as_ref()))
                }
            })
        };
        match self.site.db.write(work).await {
            Ok(address) => Redirect::to(&address).into_response(),
            Err(Refusal::Page(status, html)) => (status, html).into_response(),
            Err(Refusal::Error(error)) => self.failed(&error),
            Err(Refusal::NotLoggedIn) => self.message(
                StatusCode::FORBIDDEN,
                "Nothing was saved, because you aren't logged in. Log in from another tab, then \
                 come back here and reload the page to send it again.",
            ),
        }
    }

    fn failed(&self, error: &Error) -> Response {
        match error {
            // We never say which.
            Error::NotFound => self.message(
                StatusCode::NOT_FOUND,
                "This page doesn't exist, or you can't see it.",
            ),
            Error::Invalid(message) => self.message(StatusCode::BAD_REQUEST, message),
            Error::Busy(error) => {
                tracing::error!("no free connection to the database: {error}");
                self.message(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The site is too busy. Try again in a moment.",
                )
            }
            Error::Database(error) => {
                tracing::error!("database: {error}");
                self.message(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong. The details are in the log of the server.",
                )
            }
        }
    }

    fn message(&self, status: StatusCode, text: &str) -> Response {
        (status, Page::message(text).render(&self.header, None)).into_response()
    }
}

/// Why [`Visitor::change`] didn't change anything.
enum Refusal {
    NotLoggedIn,
    Error(Error),
    Page(StatusCode, Html),
}

impl From<r2d2::Error> for Refusal {
    fn from(error: r2d2::Error) -> Self {
        Self::Error(error.into())
    }
}

impl From<rusqlite::Error> for Refusal {
    fn from(error: rusqlite::Error) -> Self {
        Self::Error(error.into())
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
    visitor.show(|viewer| Ok(pages::home(viewer)?)).await
}

async fn object(
    visitor: Visitor,
    Path(id): Path<Id>,
    Query(PageNumber { page }): Query<PageNumber>,
) -> Response {
    let page = page.unwrap_or(1);
    visitor
        .show(move |viewer| {
            let entry = viewer.get(id)?.ok_or(Error::NotFound)?;
            Ok(pages::object(viewer, &entry, page)?)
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
        .show(move |viewer| Ok(pages::search(viewer, &q, page)?))
        .await
}

async fn not_found(visitor: Visitor) -> Response {
    visitor.failed(&Error::NotFound)
}

/// The form to add something, and what it does.
fn adding(kind: Kind) -> MethodRouter<Arc<Site>> {
    let form = async move |visitor: Visitor, Query(fields): Query<Fields>| {
        visitor
            .show_to_user(move |viewer| {
                let editor = Editor::new(viewer).ok_or(Error::NotFound)?;
                Ok(forms::page(
                    &editor,
                    Purpose::New,
                    kind,
                    &fields,
                    None,
                    html! {},
                ))
            })
            .await
    };
    let add = async move |visitor: Visitor, Form(fields): Form<Fields>| {
        if fields.button == "preview" {
            return visitor
                .show_to_user(move |viewer| {
                    let editor = Editor::new(viewer).ok_or(Error::NotFound)?;
                    actions::preview(&editor, &fields)
                })
                .await;
        }
        visitor
            .change(move |editor| actions::add(editor, kind, fields))
            .await
    };
    get(form).post(add)
}

async fn edit_page(visitor: Visitor, Path(id): Path<Id>) -> Response {
    visitor
        .show_to_user(move |viewer| actions::edit_page(viewer, id))
        .await
}

async fn edit(visitor: Visitor, Path(id): Path<Id>, Form(fields): Form<Fields>) -> Response {
    visitor
        .change(move |editor| actions::edit(editor, id, &fields))
        .await
}

async fn tag(visitor: Visitor, Path(id): Path<Id>, Form(fields): Form<Fields>) -> Response {
    visitor
        .change(move |editor| actions::tag(editor, id, &fields))
        .await
}

#[derive(Deserialize)]
struct Untag {
    tag: Id,
}

async fn untag(visitor: Visitor, Path(id): Path<Id>, Form(Untag { tag }): Form<Untag>) -> Response {
    visitor
        .change(move |editor| actions::untag(editor, id, tag))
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

async fn trash(visitor: Visitor) -> Response {
    visitor
        .show_to_user(|viewer| {
            let editor = Editor::new(viewer).ok_or(Error::NotFound)?;
            Ok(pages::trash(&editor.trash()?))
        })
        .await
}

async fn style() -> impl IntoResponse {
    let css = include_str!("../../static/style.css");
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css)
}

async fn script() -> impl IntoResponse {
    let js = include_str!("../../static/app.js");
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        js,
    )
}

/// Limits what a page can do, in case a user manages to write HTML in one.
async fn add_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; form-action 'self'; \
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
