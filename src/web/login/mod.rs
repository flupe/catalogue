//! Login with an OpenID Connect provider, like Kanidm. Nothing here is specific to
//! one of them.
//!
//! 1. `/login` sends the browser to the provider, where the person logs in.
//! 2. The provider sends them back to `/auth/callback`, with a code.
//! 3. We exchange this code for their name and groups, directly with the provider.
//!
//! Then, while they use the site, we ask the provider about them again every
//! [`MAX_AGE`] seconds. So they lose a group, or their access, soon after the provider
//! says so. If it's down, nothing changes until it's back, and the site still works.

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
use tokio::sync::Mutex;
use tower_sessions::{
    ExpiredDeletion, Expiry, Session, SessionManagerLayer,
    cookie::{SameSite, time::Duration},
};
use tower_sessions_rusqlite_store::{RusqliteStore, tokio_rusqlite};
use url::Url;

use super::{Site, add_homes, database::Database, monitoring, visitor::Visitor};
use crate::{
    engine::Graph,
    model::Person,
    store::{self, LastLogin, Transaction},
};
pub use provider::Config;
use provider::{Attempt, Callback, Identity, Provider};

/// For how many seconds we trust what the provider said about someone.
const MAX_AGE: i64 = 15 * 60;

/// Does the logins. `axum-login` calls this a backend.
#[derive(Clone)]
pub struct Login {
    provider: Provider,
    db: Database,
    /// Taken to ask about someone again, because a refresh token may only work once.
    refreshing: Arc<Mutex<()>>,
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
        let identity = self.provider.finish(attempt, callback).await?;
        let name = identity.name.clone();
        if identity.refresh_token.is_none() {
            tracing::warn!(
                "the provider gave no refresh token, so the groups of ~{name} will only \
                 change at their next login"
            );
        }
        self.save(identity).await?;
        Ok(User { name })
    }

    async fn save(&self, identity: Identity) -> anyhow::Result<()> {
        let Identity {
            name,
            groups,
            refresh_token,
        } = identity;
        let user = Person::User(name.clone());
        self.db
            .write(move |db, _| {
                let token = refresh_token.as_deref();
                anyhow::Ok(store::save_login(db, &name, &groups, token)?)
            })
            .await?;
        // Afterwards, because the graph only knows the new groups once they are saved.
        self.db
            .write(move |db, graph| add_homes(db, graph, user))
            .await
    }

    /// The last login of a user, and whether to ask the provider about them again.
    async fn last_login(&self, name: &str) -> anyhow::Result<Option<(LastLogin, bool)>> {
        let name = name.to_owned();
        let read = move |db: &Transaction, _: &Graph| anyhow::Ok(store::last_login(db, &name)?);
        Ok(self.db.read(read).await?.map(|login| {
            let is_old = login.age >= MAX_AGE && login.refresh_token.is_some();
            (login, is_old)
        }))
    }

    /// Asks the provider about a user again, if nobody has just done it.
    async fn refresh(&self, name: String) -> anyhow::Result<()> {
        let _guard = self.refreshing.lock().await;
        let Some((login, true)) = self.last_login(&name).await? else {
            return Ok(());
        };
        let token = login.refresh_token.unwrap_or_default();
        match self.provider.refresh(token).await {
            Ok(Some(identity)) if identity.name == name => self.save(identity).await,
            Ok(_) => {
                tracing::info!("the provider wants ~{name} to log in again");
                let end = move |db: &Transaction, _: &Graph| Ok(store::end_login(db, &name)?);
                self.db.write(end).await
            }
            Err(error) => {
                tracing::warn!("can't update the groups of ~{name}: {error:#}");
                monitoring::group_refresh_failed();
                let postpone =
                    move |db: &Transaction, _: &Graph| Ok(store::postpone_check(db, &name)?);
                self.db.write(postpone).await
            }
        }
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

    /// This happens at each request. Without a user, the session is over.
    async fn get_user(&self, name: &UserId<Self>) -> Result<Option<User>, Failure> {
        let mut login = self.last_login(name).await.map_err(Failure)?;
        if let Some((_, true)) = login {
            // In a separate task, which goes on if the browser doesn't wait: otherwise,
            // we could lose the new refresh token.
            let (this, user) = (self.clone(), name.clone());
            let refresh = tokio::spawn(async move { this.refresh(user).await });
            (refresh.await.map_err(anyhow::Error::from))
                .and_then(|result| result)
                .map_err(Failure)?;
            login = self.last_login(name).await.map_err(Failure)?;
        }
        Ok(login.map(|_| User { name: name.clone() }))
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
        refreshing: Arc::default(),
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
