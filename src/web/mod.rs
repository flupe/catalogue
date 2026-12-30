//! The web site.
//!
//! A request goes to a function of `routes.rs`. It asks its `Visitor` to show one of
//! the `pages`, or to do one of the `actions` of the `forms`.

mod actions;
mod address;
mod assets;
mod database;
mod forms;
mod livereload;
mod login;
pub mod monitoring;
mod pages;
mod place;
mod routes;
mod suggestions;
mod visitor;

use std::{path::Path, sync::Arc};

use axum::{
    Router,
    http::{HeaderValue, header},
    middleware,
    response::Response,
};
use tower_http::csrf::CsrfLayer;
use url::Url;

use crate::{
    editor::Editor,
    engine::Graph,
    model::Person,
    store::{Pool, Transaction},
    viewer::Viewer,
};
use database::Database;
pub use livereload::with_livereload;
pub use login::Config as LoginConfig;

/// What all the requests share.
struct Site {
    db: Database,
    /// Who is looking, when they are not logged in.
    default_viewer: Person,
    can_login: bool,
    /// Public address, if we were told.
    url: Option<Url>,
}

/// How people are identified.
#[expect(clippy::large_enum_variant, reason = "there is only one")]
pub enum Access {
    Login(LoginConfig),
    /// Everyone is this person, without any login.
    Always(Person),
}

/// `file` is the one of the database, where the sessions are kept too.
pub async fn router(pool: Pool, file: Option<&Path>, access: Access) -> anyhow::Result<Router> {
    let db = Database::new(pool)?;
    let routes = routes::routes();
    let (routes, default_viewer, url) = match access {
        Access::Always(person) => {
            if person.is_user() {
                let user = person.clone();
                db.write(move |db, graph| add_homes(db, graph, user))
                    .await?;
            }
            (routes, person, None)
        }
        Access::Login(config) => {
            let url = config.url.clone();
            let routes = login::add_to(routes, config, db.clone(), file).await?;
            (routes, Person::Public, Some(url))
        }
    };
    let site = Site {
        db,
        default_viewer,
        can_login: url.is_some(),
        url,
    };
    Ok(routes
        // Refuses the forms sent from other sites.
        .layer(CsrfLayer::new())
        .layer(middleware::map_response(add_headers))
        .layer(middleware::from_fn(monitoring::request))
        .with_state(Arc::new(site)))
}

/// See [`Editor::add_homes`].
fn add_homes(db: &Transaction, graph: &Graph, user: Person) -> anyhow::Result<()> {
    let viewer = Viewer::new(db, graph, user);
    Editor::new(&viewer)?.add_homes()?;
    Ok(())
}

/// Limits what a page can do, in case a user manages to write HTML in one.
async fn add_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    // Pages depend on who is looking.
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("private, no-cache"));
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; form-action 'self'; \
             base-uri 'none'; frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
