//! Login with an OpenID Connect provider, like Authelia. Nothing here is specific
//! to one of them.
//!
//! 1. `/login` sends the browser to the provider, where the person logs in.
//! 2. The provider sends them back to `/auth/callback`, with a code.
//! 3. We exchange this code for their name and groups, directly with the provider.
//!
//! The provider is only contacted during a login. If it's down, the rest of the
//! site still works.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, anyhow, bail, ensure};
use axum::{
    Router,
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_login::{AuthSession, AuthUser, AuthnBackend, UserId};
use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, UserInfoClaims,
    core::{CoreClient, CoreGenderClaim, CoreProviderMetadata, CoreResponseType},
    reqwest,
};
use serde::{Deserialize, Serialize};
use tower_sessions::Session;
use url::Url;

use super::{Database, Site, Visitor};
use crate::{model::Person, store};

/// What the provider needs to know about us, and the other way around.
pub struct Config {
    /// Public address of the site.
    pub url: Url,
    /// Address of the provider, exactly as it calls itself.
    pub issuer: IssuerUrl,
    pub client_id: ClientId,
    pub client_secret: ClientSecret,
}

/// Does the logins. `axum-login` calls this a backend.
#[derive(Clone)]
pub struct Login {
    config: Arc<Config>,
    http: reqwest::Client,
    db: Database,
}

/// Someone who is logged in.
#[derive(Clone, Debug)]
pub struct User {
    pub name: String,
}

/// What we must remember between the two steps, in the session. The provider sends
/// back, or needs, each of these random values. This proves that the login was
/// started by us, in this browser.
#[derive(Serialize, Deserialize)]
pub struct Attempt {
    state: CsrfToken,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
    /// The page to come back to.
    back: String,
}

/// What the provider adds to the address when it sends the browser back: a code, or
/// an error.
#[derive(Deserialize)]
pub struct Callback {
    state: Option<CsrfToken>,
    code: Option<AuthorizationCode>,
    error: Option<String>,
    error_description: Option<String>,
}

/// What we want to know about the user, besides the standard fields.
#[derive(Debug, Serialize, Deserialize)]
struct Groups {
    #[serde(default)]
    groups: Vec<String>,
}

impl AdditionalClaims for Groups {}

/// Our side of the protocol, once we know the addresses of the provider.
type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

impl Login {
    pub fn new(config: Config, db: Database) -> reqwest::Result<Self> {
        let http = reqwest::Client::builder()
            // Following them could make us send requests anywhere.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self {
            config: Arc::new(config),
            http,
            db,
        })
    }

    async fn client(&self) -> anyhow::Result<Client> {
        let Config {
            url,
            issuer,
            client_id,
            client_secret,
        } = &*self.config;
        let provider = CoreProviderMetadata::discover_async(issuer.clone(), &self.http)
            .await
            .with_context(|| format!("can't get the configuration of {}", issuer.as_str()))?;
        let client = CoreClient::from_provider_metadata(
            provider,
            client_id.clone(),
            Some(client_secret.clone()),
        );
        Ok(client.set_redirect_uri(RedirectUrl::from_url(url.join("/auth/callback")?)))
    }

    /// Returns where to send the browser.
    async fn start(&self, back: String) -> anyhow::Result<(Url, Attempt)> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (address, state, nonce) = self
            .client()
            .await?
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("profile".into()))
            .add_scope(Scope::new("groups".into()))
            .set_pkce_challenge(challenge)
            .url();
        let attempt = Attempt {
            state,
            nonce,
            verifier,
            back,
        };
        Ok((address, attempt))
    }

    /// Asks the provider who has logged in, and saves their groups.
    async fn finish(&self, attempt: Attempt, callback: Callback) -> anyhow::Result<User> {
        let state = callback.state.context("the state is missing")?;
        ensure!(
            state.secret() == attempt.state.secret(),
            "this isn't the login that was started"
        );
        if let Some(error) = callback.error {
            let description = callback.error_description.unwrap_or_default();
            bail!("the provider refused: {error} {description}");
        }
        let code = callback.code.context("the code is missing")?;

        let client = self.client().await?;
        let tokens = client
            .exchange_code(code)?
            .set_pkce_verifier(attempt.verifier)
            .request_async(&self.http)
            .await
            .context("the provider refused the code")?;
        let claims = tokens
            .id_token()
            .context("the provider didn't give an id token")?
            .claims(&client.id_token_verifier(), &attempt.nonce)
            .context("the id token isn't valid")?;
        // The id token can also contain the name and groups, but providers don't all
        // put them there.
        let user: UserInfoClaims<Groups, CoreGenderClaim> = client
            .user_info(
                tokens.access_token().clone(),
                Some(claims.subject().clone()),
            )?
            .request_async(&self.http)
            .await
            .context("can't get the name and groups of the user")?;

        let name = user
            .preferred_username()
            .context("the provider didn't give a preferred_username")?;
        let Person::User(name) = format!("u:{}", name.as_str()).parse()? else {
            bail!("this isn't a user");
        };
        let mut groups = Vec::new();
        for group in &user.additional_claims().groups {
            match format!("g:{group}").parse() {
                Ok(person @ Person::Group(_)) => groups.push(person),
                // One could also be named like our special groups, "public" for example.
                _ => tracing::warn!("ignored the group {group:?} of u:{name}"),
            }
        }
        let user = User { name };
        let name = user.name.clone();
        self.db
            .write(move |db| anyhow::Ok(store::set_groups(db, &name, &groups)?))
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
        self.finish(attempt, callback)
            .await
            .map(Some)
            .map_err(Failure)
    }

    async fn get_user(&self, name: &UserId<Self>) -> Result<Option<User>, Failure> {
        Ok(Some(User { name: name.clone() }))
    }
}

pub fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/logout", post(logout))
}

/// Name of the [`Attempt`] in the session.
const ATTEMPT: &str = "login";

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    to: String,
}

async fn login(
    visitor: Visitor,
    auth: AuthSession<Login>,
    session: Session,
    Query(Back { to }): Query<Back>,
) -> Response {
    let login = auth.backend();
    let start = async || {
        let (address, attempt) = login.start(local_page(&login.config.url, &to)).await?;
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
