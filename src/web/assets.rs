//! The assets of `static/`, included in the binary

use axum::http::header;
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "static/"]
struct Assets;

/// The address of a static asset, for webpages.
/// This adds a query string with the hash, for caching.
pub fn address(path: &str) -> String {
    let Some(file) = Assets::get(path) else {
        tracing::error!("static/{path} is missing");
        return format!("/{path}");
    };
    let [a, b, c, d, ..] = file.metadata.sha256_hash();
    format!("/{path}?v={:x}", u32::from_be_bytes([a, b, c, d]))
}

/// Fetching the asset at a given path if it exists
pub fn serve_assets(path: &str) -> Option<Response> {
    let file = Assets::get(path.strip_prefix('/')?)?;
    let headers = [
        (header::CONTENT_TYPE, file.metadata.mimetype()),
        (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
    ];
    Some((headers, file.data).into_response())
}
