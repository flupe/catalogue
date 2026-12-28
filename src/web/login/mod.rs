//! Login with an OpenID Connect provider, like Authelia. Nothing here is specific
//! to one of them.
//!
//! 1. `/login` sends the browser to the provider, where the person logs in.
//! 2. The provider sends them back to `/auth/callback`, with a code.
//! 3. We exchange this code for their name and groups, directly with the provider.
//!
//! The provider is only contacted during a login. If it's down, the rest of the
//! site still works.

mod provider;

use std::{path::Path, sync::Arc};

use anyhow::{Context, anyhow};
use axum::{
    Router,
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_login::{AuthManagerLayerBuilder, AuthSession, AuthUser, AuthnBackend, UserId};
use serde::Deserialize;
use tower_sessions::{
    ExpiredDeletion, Expiry, Session, SessionManagerLayer,
    cookie::{SameSite, time::Duration},
};
use tower_sessions_rusqlite_store::{RusqliteStore, tokio_rusqlite};
use url::Url;

use super::{Site, add_homes, database::Database, visitor::Visitor};
use crate::{model::Person, store};
pub use provider::Config;
use provider::{Attempt, Callback, Identity, Provider};

/// Does the logins. `axum-login` calls this a backend.
#[derive(Clone)]
pub struct Login {
    provider: Provider,
    db: Database,
}

/// Someone who is logged in.
#[derive(Clone, Debug)]
pub struct User {
    /// Without `~`.
    pub name: String,
}

impl Login {
    /// Finds who has logged in, saves their groups, and creates the missing homes.
    async fn finish(&self, attempt: Attempt, callback: Callback) -> anyhow::Result<User> {
        let Identity { name, groups } = self.provider.finish(attempt, callback).await?;
        let user = User { name: name.clone() };
        self.db
            .write(move |db| {
                store::set_groups(db, &name, &groups)?;
                add_homes(db, Person::User(name))
            })
            .await?;
        Ok(user)
    }
}

/// An error of a login, only shown in the log.
#[derive(Debug, thiserror::Error)]
#[error("{0:#}")]
pub struct Failure(anyhow::Error);

impl AuthUser for User {
    type Id = String;

    fn id(&self) -> String {
        self.name.clone()
    }

    /// Sessions become invalid when this changes. It's meant for passwords, which we
    /// don't have.
    fn session_auth_hash(&self) -> &[u8] {
        &[]
    }
}

impl AuthnBackend for Login {
    type User = User;
    type Credentials = (Attempt, Callback);
    type Error = Failure;

    async fn authenticate(
        &self,
        (attempt, callback): Self::Credentials,
    ) -> Result<Option<User>, Failure> {
        let user = self.finish(attempt, callback).await.map_err(Failure)?;
        Ok(Some(user))
    }

    async fn get_user(&self, name: &UserId<Self>) -> Result<Option<User>, Failure> {
        Ok(Some(User { name: name.clone() }))
    }
}

/// Adds the login to the site. `file` is where to keep the sessions. Without it,
/// they are lost when the server stops.
pub async fn add_to(
    site: Router<Arc<Site>>,
    config: Config,
    db: Database,
    file: Option<&Path>,
) -> anyhow::Result<Router<Arc<Site>>> {
    let sessions = SessionManagerLayer::new(open_sessions(file).await?)
        .with_name("session")
        .with_expiry(Expiry::OnInactivity(Duration::days(7)))
        // "Strict" would hide the cookie when coming back from the provider.
        .with_same_site(SameSite::Lax)
        .with_secure(config.url.scheme() == "https");
    let login = Login {
        provider: Provider::new(config)?,
        db,
    };
    Ok(site
        .route("/login", get(start))
        .route("/auth/callback", get(callback))
        .route("/logout", post(logout))
        .layer(AuthManagerLayerBuilder::new(login, sessions).build()))
}

async fn open_sessions(file: Option<&Path>) -> anyhow::Result<RusqliteStore> {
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

/// Name of the [`Attempt`] in the session.
const ATTEMPT: &str = "login";

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    to: String,
}

async fn start(
    visitor: Visitor,
    auth: AuthSession<Login>,
    session: Session,
    Query(Back { to }): Query<Back>,
) -> Response {
    let provider = &auth.backend().provider;
    let start = async || {
        let (address, attempt) = provider.start(local_page(provider.site(), &to)).await?;
        session.insert(ATTEMPT, attempt).await?;
        anyhow::Ok(address)
    };
    match start().await {
        Ok(address) => Redirect::to(address.as_str()).into_response(),
        Err(error) => failed(&visitor, &error),
    }
}

async fn callback(
    visitor: Visitor,
    auth: AuthSession<Login>,
    session: Session,
    Query(callback): Query<Callback>,
) -> Response {
    let finish = async || {
        // Removed, because it can only be used once.
        let attempt: Attempt = (session.remove(ATTEMPT).await?).context("no login was started")?;
        let back = attempt.back.clone();
        let user = auth.authenticate((attempt, callback)).await?;
        auth.login(&user.ok_or_else(|| anyhow!("no user"))?).await?;
        anyhow::Ok(back)
    };
    match finish().await {
        Ok(back) => Redirect::to(&back).into_response(),
        Err(error) => failed(&visitor, &error),
    }
}

async fn logout(visitor: Visitor, auth: AuthSession<Login>) -> Response {
    match auth.logout().await {
        Ok(_) => Redirect::to("/").into_response(),
        Err(error) => failed(&visitor, &error.into()),
    }
}

fn failed(visitor: &Visitor, error: &anyhow::Error) -> Response {
    tracing::error!("login: {error:#}");
    visitor.message(
        StatusCode::BAD_GATEWAY,
        "Logging in didn't work. You can try again, or keep browsing without an account.",
    )
}

/// Where to go after a login: the address of a page of this site, without the
/// domain. If it's one of another site, returns the home page instead: a link to our
/// login must not lead there. The same goes for the pages of the login itself.
fn local_page(site: &Url, page: &str) -> String {
    match site.join(page) {
        Ok(url)
            if url.origin() == site.origin()
                && !["/login", "/auth/callback"].contains(&url.path()) =>
        {
            url[url::Position::BeforePath..url::Position::AfterQuery].to_owned()
        }
        _ => "/".to_owned(),
    }
}
