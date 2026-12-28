//! What we say to the provider, following OpenID Connect.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, bail, ensure};
use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, UserInfoClaims,
    core::{CoreClient, CoreGenderClaim, CoreProviderMetadata, CoreResponseType},
    reqwest,
};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::model::Person;

/// What the provider needs to know about us, and the other way around.
pub struct Config {
    /// Public address of the site.
    pub url: Url,
    /// Address of the provider, exactly as it calls itself.
    pub issuer: IssuerUrl,
    pub client_id: ClientId,
    pub client_secret: ClientSecret,
}

/// The provider, seen from our site.
#[derive(Clone)]
pub struct Provider {
    config: Arc<Config>,
    http: reqwest::Client,
}

/// Who has logged in, according to the provider.
pub struct Identity {
    /// Without `u:`.
    pub name: String,
    pub groups: Vec<Person>,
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
    pub back: String,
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

impl Provider {
    pub fn new(config: Config) -> reqwest::Result<Self> {
        let http = reqwest::Client::builder()
            // Following them could make us send requests anywhere.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self {
            config: Arc::new(config),
            http,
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

    /// Address of our site.
    pub fn site(&self) -> &Url {
        &self.config.url
    }

    /// Returns where to send the browser, and what to remember until it's back.
    pub async fn start(&self, back: String) -> anyhow::Result<(Url, Attempt)> {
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

    /// Asks the provider who has logged in.
    pub async fn finish(&self, attempt: Attempt, callback: Callback) -> anyhow::Result<Identity> {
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
        Ok(Identity { name, groups })
    }
}
