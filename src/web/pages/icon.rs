//! The icons. The style gives them their size and colors.

use maud::{Html, html};

use crate::model::Kind;

/// The last part is a dot, for the hole.
const NAMETAG: &str =
    "M2.5 2.5H8l5.6 5.6a1 1 0 0 1 0 1.4l-4.1 4.1a1 1 0 0 1-1.4 0L2.5 8zM5.5 5.5h.01";

/// A page marker for a bookmark, a nametag for a tag, a magic wand for a query.
pub fn icon(kind: Kind) -> Html {
    let (class, path) = match kind {
        Kind::Bookmark => (
            "icon bookmark",
            "M4 2.5a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1V14l-4-3-4 3z",
        ),
        Kind::Tag => ("icon tag", NAMETAG),
        Kind::Query => (
            "icon query",
            "M2 14 9.5 6.5M12 1.5v5M9.5 4h5M5.5 1.5v3M4 3h3M13 9.5v3M11.5 11h3",
        ),
    };
    draw(class, path)
}

/// The icon of a tag, in the color of the text around it.
pub fn nametag() -> Html {
    draw("icon", NAMETAG)
}

pub fn trash_can() -> Html {
    draw(
        "icon",
        "M2.5 4.5h11M6 4.5V2.5h4v2M4 4.5l.6 9h6.8l.6-9M6.7 7v4M9.3 7v4",
    )
}

/// For the settings.
pub fn gear() -> Html {
    draw(
        "icon",
        "M6.7 3.5L6.9 1.7L9.1 1.7L9.3 3.5L10.3 3.9L11.7 2.8L13.2 4.3L12.1 5.7L12.5 6.7L14.3 6.9L14.3 9.1L12.5 9.3L12.1 10.3L13.2 11.7L11.7 13.2L10.3 12.1L9.3 12.5L9.1 14.3L6.9 14.3L6.7 12.5L5.7 12.1L4.3 13.2L2.8 11.7L3.9 10.3L3.5 9.3L1.7 9.1L1.7 6.9L3.5 6.7L3.9 5.7L2.8 4.3L4.3 2.8L5.7 3.9zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4",
    )
}

/// An arrow into a tray, for an import.
pub fn tray() -> Html {
    draw("icon", "M8 2v8M4.5 6.8 8 10.3l3.5-3.5M2.5 10v3.5h11V10")
}

pub fn sun() -> Html {
    draw(
        "icon",
        "M8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6M8 1.5v1M8 13.5v1M1.5 8h1M13.5 8h1M3.4 3.4l.7.7M11.9 \
         11.9l.7.7M3.4 12.6l.7-.7M11.9 4.1l.7-.7",
    )
}

pub fn moon() -> Html {
    draw("icon", "M13.5 9.5A6 6 0 0 1 6.5 2.5a6 6 0 1 0 7 7z")
}

pub fn screen() -> Html {
    draw("icon", "M2 3h12v8H2zM8 11v2.5M5.5 13.5h5")
}

fn draw(class: &str, path: &str) -> Html {
    html! {
        svg class=(class) viewBox="0 0 16 16" aria-hidden="true" { path d=(path) {} }
    }
}
