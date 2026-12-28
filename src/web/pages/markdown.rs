//! Descriptions are written in Markdown, and converted each time they are shown.

use comrak::{Options, markdown_to_html};
use maud::Html;

/// Safe with any text: comrak drops links like `javascript:`, and HTML is shown as it
/// was typed.
pub fn markdown(text: &str) -> Html {
    let mut options = Options::default();
    options.render.escape = true;
    // Line breaks stay where they were typed.
    options.render.hardbreaks = true;
    options.extension.autolink = true;
    options.extension.strikethrough = true;
    options.extension.table = true;
    Html::from_already_escaped(markdown_to_html(text, &options))
}
