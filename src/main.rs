//! The web server.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, ensure};
use catalogue::{model::Person, store, web};
use clap::Parser;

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

    /// Who is looking, for example u:lucas. This replaces the login for now, so
    /// anyone but g:public is only accepted on a local address.
    #[arg(long, value_name = "PERSON", default_value = "g:public")]
    viewer: Person,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let options = Options::parse();
    ensure!(
        options.viewer == Person::Public || options.listen.ip().is_loopback(),
        "--viewer would let anyone read everything that {} can, so it needs a local address",
        options.viewer
    );
    let db = match &options.db {
        Some(file) => {
            store::open(file).with_context(|| format!("can't open {}", file.display()))?
        }
        None => {
            let db = store::open_in_memory()?;
            db.execute_batch(include_str!("sample.sql"))?;
            db
        }
    };
    let listener = tokio::net::TcpListener::bind(options.listen)
        .await
        .with_context(|| format!("can't listen on {}", options.listen))?;
    println!("http://{}", listener.local_addr()?);
    axum::serve(listener, web::router(db, options.viewer)).await?;
    Ok(())
}
