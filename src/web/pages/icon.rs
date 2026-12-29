//! The icons. The style gives them their size and colors.

use maud::{Html, html};

use crate::model::Kind;

/// A page marker for a bookmark, a nametag for a tag, a magic wand for a query.
pub fn icon(kind: Kind) -> Html {
    let (class, path) = match kind {
        Kind::Bookmark => (
            "icon bookmark",
            "M4 2.5a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1V14l-4-3-4 3z",
        ),
        // The last part is a dot, for the hole.
        Kind::Tag => (
            "icon tag",
            "M2.5 2.5H8l5.6 5.6a1 1 0 0 1 0 1.4l-4.1 4.1a1 1 0 0 1-1.4 0L2.5 8zM5.5 5.5h.01",
        ),
        Kind::Query => (
            "icon query",
            "M2 14 9.5 6.5M12 1.5v5M9.5 4h5M5.5 1.5v3M4 3h3M13 9.5v3M11.5 11h3",
        ),
    };
    draw(class, path)
}

pub fn trash_can() -> Html {
    draw(
        "icon",
        "M2.5 4.5h11M6 4.5V2.5h4v2M4 4.5l.6 9h6.8l.6-9M6.7 7v4M9.3 7v4",
    )
}

fn draw(class: &str, path: &str) -> Html {
    html! {
        svg class=(class) viewBox="0 0 16 16" aria-hidden="true" { path d=(path) {} }
    }
}
