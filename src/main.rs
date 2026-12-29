//! The web server.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, ensure};
use catalogue::{
    model::{InvalidPerson, Person},
    store,
    web::{self, Access, LoginConfig},
};
use clap::Parser;
use openidconnect::{ClientId, ClientSecret, IssuerUrl};
use tracing_subscriber::EnvFilter;
use url::Url;

/// A collaborative bookmark index.
#[derive(Parser)]
struct Options {
    /// Database, created if needed. By default, a made-up catalogue, which is never
    /// saved.
    #[arg(long, value_name = "FILE")]
    db: Option<PathBuf>,

    /// Address and port to listen on.
    #[arg(long, value_name = "ADDRESS", default_value = "127.0.0.1:8080")]
    listen: SocketAddr,

    /// Another address and port, where Prometheus can read metrics at `/metrics`. Anyone
    /// who can connect to it can read them.
    #[arg(long, value_name = "ADDRESS")]
    metrics_listen: Option<SocketAddr>,

    /// Address of the OpenID Connect provider, exactly as it calls itself.
    #[arg(long, value_name = "URL", value_parser = issuer, requires_all = ["url", "client_secret_file"])]
    issuer: Option<IssuerUrl>,

    /// Public address of this site. The provider must accept to send people back to
    /// URL/auth/callback.
    #[arg(long, requires = "issuer")]
    url: Option<Url>,

    /// Name of this site for the provider.
    #[arg(long, value_name = "ID", default_value = "catalogue")]
    client_id: String,

    /// File containing the secret given by the provider.
    #[arg(long, value_name = "FILE", requires = "issuer")]
    client_secret_file: Option<PathBuf>,

    /// The claim where the provider puts the groups of each person. With another one than
    /// `groups`, the scope `groups` isn't requested.
    #[arg(long, value_name = "NAME", default_value = "groups")]
    groups_claim: String,

    /// Name of a user, to be logged in as them without a password. Only accepted on a
    /// local address.
    #[arg(long, value_name = "NAME", value_parser = user, conflicts_with = "issuer")]
    viewer: Option<Person>,

    /// Reload the open pages when the server restarts, to work on their design.
    #[arg(long)]
    livereload: bool,
}

/// Reads the name of a user, without the `~`.
fn user(name: &str) -> Result<Person, InvalidPerson> {
    format!("~{name}").parse()
}

/// `IssuerUrl` can't be read directly from an option.
fn issuer(s: &str) -> Result<IssuerUrl, url::ParseError> {
    IssuerUrl::new(s.to_owned())
}

impl Options {
    fn access(&self) -> anyhow::Result<Access> {
        let (Some(issuer), Some(url), Some(file)) =
            (&self.issuer, &self.url, &self.client_secret_file)
        else {
            let Some(user) = &self.viewer else {
                return Ok(Access::Always(Person::Public));
            };
            ensure!(
                self.listen.ip().is_loopback(),
                "--viewer would let anyone act as {user}, so it needs a local address"
            );
            return Ok(Access::Always(user.clone()));
        };
        ensure!(
            matches!(url.scheme(), "http" | "https") && url.path() == "/" && url.query().is_none(),
            "--url should look like https://catalogue.example.org"
        );
        let secret = std::fs::read_to_string(file)
            .with_context(|| format!("can't read {}", file.display()))?;
        Ok(Access::Login(LoginConfig {
            url: url.clone(),
            issuer: issuer.clone(),
            client_id: ClientId::new(self.client_id.clone()),
            client_secret: ClientSecret::new(secret.trim().to_owned()),
            groups_claim: self.groups_claim.clone(),
        }))
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("info,refinery_core=warn"))
        .init();
    let options = Options::parse();
    let access = options.access()?;
    if let Some(address) = options.metrics_listen {
        web::monitoring::serve(address).await?;
    }
    let db = match &options.db {
        Some(file) => {
            store::open(file).with_context(|| format!("can't open {}", file.display()))?
        }
        None => {
            let db = store::open_in_memory()?;
            db.get()?.execute_batch(include_str!("sample.sql"))?;
            db
        }
    };
    let mut site = web::router(db, options.db.as_deref(), access).await?;
    if options.livereload {
        site = web::with_livereload(site);
    }
    let listener = tokio::net::TcpListener::bind(options.listen)
        .await
        .with_context(|| format!("can't listen on {}", options.listen))?;
    println!("http://{}", listener.local_addr()?);
    axum::serve(listener, site).await?;
    Ok(())
}
