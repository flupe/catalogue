//! Reloads the open pages when the server restarts, to work on their design.

use axum::{
    Router,
    http::{HeaderValue, header},
    middleware,
    response::Response,
};
use tower_livereload::LiveReloadLayer;

/// Adds a script to each page. Only for development, because it needs weaker
/// limits on what pages can do.
pub fn with_livereload(site: Router) -> Router {
    site.layer(middleware::map_response(allow_script))
        .layer(LiveReloadLayer::new())
}

async fn allow_script(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self' 'unsafe-inline'"),
    );
    response
}
