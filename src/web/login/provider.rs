//! What we say to the provider, following OpenID Connect.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::{Context, bail, ensure};
use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RefreshToken, RequestTokenError, Scope,
    SubjectIdentifier, TokenResponse, UserInfoClaims,
    core::{
        CoreClient, CoreErrorResponseType, CoreGenderClaim, CoreProviderMetadata, CoreResponseType,
        CoreTokenResponse,
    },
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
    /// The field where the provider puts the groups of someone. `groups` is the usual one.
    pub groups_claim: String,
}

/// The usual field for groups, and the scope to ask for it.
const GROUPS: &str = "groups";

/// The provider, seen from our site.
#[derive(Clone)]
pub struct Provider {
    config: Arc<Config>,
    http: reqwest::Client,
}

/// Who has logged in, according to the provider.
pub struct Identity {
    /// Without `~`.
    pub name: String,
    pub groups: Vec<Person>,
    /// To ask again later, with [`Provider::refresh`]. Not all providers give one.
    pub refresh_token: Option<String>,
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

/// What the provider says about the user, besides the standard fields.
#[derive(Debug, Serialize, Deserialize)]
struct OtherClaims(HashMap<String, serde_json::Value>);

impl AdditionalClaims for OtherClaims {}

impl OtherClaims {
    /// Nobody has to be in a group, so the field can be missing.
    fn groups(&self, claim: &str) -> anyhow::Result<Vec<String>> {
        let Some(groups) = self.0.get(claim) else {
            return Ok(vec![]);
        };
        Vec::deserialize(groups).with_context(|| format!("{claim:?} isn't a list of names"))
    }
}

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

    /// What the provider says about itself, then our side.
    async fn client(&self) -> anyhow::Result<(CoreProviderMetadata, Client)> {
        let Config {
            url,
            issuer,
            client_id,
            client_secret,
            ..
        } = &*self.config;
        let provider = CoreProviderMetadata::discover_async(issuer.clone(), &self.http)
            .await
            .with_context(|| format!("can't get the configuration of {}", issuer.as_str()))?;
        let client = CoreClient::from_provider_metadata(
            provider.clone(),
            client_id.clone(),
            Some(client_secret.clone()),
        );
        let redirect = RedirectUrl::from_url(url.join("/auth/callback")?);
        Ok((provider, client.set_redirect_uri(redirect)))
    }

    /// Address of our site.
    pub fn site(&self) -> &Url {
        &self.config.url
    }

    /// Returns where to send the browser, and what to remember until it's back.
    pub async fn start(&self, back: String) -> anyhow::Result<(Url, Attempt)> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (provider, client) = self.client().await?;
        // Some only give a refresh token with this one, and others don't know it.
        let offline = Scope::new("offline_access".into());
        let known = provider.scopes_supported().into_iter().flatten();
        let offline = known.filter(|scope| **scope == offline).take(1).cloned();
        // Another field comes from the configuration of the provider, not from a scope.
        let is_usual = self.config.groups_claim == GROUPS;
        let groups = is_usual.then(|| Scope::new(GROUPS.into()));
        let (address, state, nonce) = client
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("profile".into()))
            .add_scopes(groups)
            .add_scopes(offline)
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

        let (_, client) = self.client().await?;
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
        let subject = claims.subject().clone();
        self.identity(&client, &tokens, Some(subject)).await
    }

    /// Asks about someone again, without them. Returns `None` if the provider refuses:
    /// their account may be closed, or it only wants them to log in again.
    pub async fn refresh(&self, token: String) -> anyhow::Result<Option<Identity>> {
        let token = RefreshToken::new(token);
        let (_, client) = self.client().await?;
        let answer = client
            .exchange_refresh_token(&token)?
            .request_async(&self.http)
            .await;
        let tokens = match answer {
            Ok(tokens) => tokens,
            Err(RequestTokenError::ServerResponse(error))
                if *error.error() == CoreErrorResponseType::InvalidGrant =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error).context("can't use the refresh token"),
        };
        let mut identity = self.identity(&client, &tokens, None).await?;
        // Without a new one, the old one is still good.
        identity
            .refresh_token
            .get_or_insert_with(|| token.into_secret());
        Ok(Some(identity))
    }

    /// Asks who these tokens are about. If we already know their `subject`, it must be
    /// the same.
    async fn identity(
        &self,
        client: &Client,
        tokens: &CoreTokenResponse,
        subject: Option<SubjectIdentifier>,
    ) -> anyhow::Result<Identity> {
        // The id token can also contain the name and groups, but providers don't all
        // put them there.
        let user: UserInfoClaims<OtherClaims, CoreGenderClaim> = client
            .user_info(tokens.access_token().clone(), subject)?
            .request_async(&self.http)
            .await
            .context("can't get the name and groups of the user")?;

        let name = user
            .preferred_username()
            .context("the provider didn't give a preferred_username")?;
        let Person::User(name) = format!("~{}", name.as_str()).parse()? else {
            bail!("this isn't a user");
        };
        let mut groups = Vec::new();
        for group in user.additional_claims().groups(&self.config.groups_claim)? {
            match format!("@{group}").parse() {
                Ok(person @ Person::Group(_)) => groups.push(person),
                // Some characters aren't possible in names.
                _ => tracing::warn!("ignored the group {group:?} of ~{name}"),
            }
        }
        let refresh_token = tokens.refresh_token().map(|token| token.secret().clone());
        Ok(Identity {
            name,
            groups,
            refresh_token,
        })
    }
}
