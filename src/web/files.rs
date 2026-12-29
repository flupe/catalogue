//! The files of `static/`, which are included in the program.

use std::hash::{DefaultHasher, Hash, Hasher};

use axum::{
    http::header,
    response::{IntoResponse, Response},
};

pub struct File {
    /// Its address.
    pub path: &'static str,
    mime_type: &'static str,
    contents: &'static str,
}

pub const STYLE: File = File {
    path: "/style.css",
    mime_type: "text/css; charset=utf-8",
    contents: include_str!("../../static/style.css"),
};

pub const APP: File = File {
    path: "/app.js",
    mime_type: "text/javascript; charset=utf-8",
    contents: include_str!("../../static/app.js"),
};

pub const TREE: File = File {
    path: "/tree.js",
    mime_type: "text/javascript; charset=utf-8",
    contents: include_str!("../../static/tree.js"),
};

pub const TREE_WIDTH: File = File {
    path: "/tree-width.js",
    mime_type: "text/javascript; charset=utf-8",
    contents: include_str!("../../static/tree-width.js"),
};

pub const THEME: File = File {
    path: "/theme.js",
    mime_type: "text/javascript; charset=utf-8",
    contents: include_str!("../../static/theme.js"),
};

impl File {
    /// Its address for the pages, which changes with its contents. So browsers can keep
    /// it forever, and going from page to page doesn't wait for it.
    pub fn address(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.contents.hash(&mut hasher);
        format!("{}?v={:x}", self.path, hasher.finish())
    }

    pub fn answer(&self) -> Response {
        let headers = [
            (header::CONTENT_TYPE, self.mime_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ];
        (headers, self.contents).into_response()
    }
}
