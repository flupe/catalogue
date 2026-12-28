//! Pieces of forms.

use maud::{Html, html};

use super::{Button, Problem};

/// `name` is also the id of the field, for the label.
pub fn field(name: &str, label: &str, help: &str, control: Html) -> Html {
    html! {
        div.field {
            label for=(name) { (label) }
            (control)
            @if !help.is_empty() { p.help { (help) } }
        }
    }
}

pub fn text(name: &str, value: &str) -> Html {
    html! { input id=(name) name=(name) value=(value) required; }
}

/// Leaves room for the suggestions of `app.js`, under a field with `data-complete`.
pub fn completed(input: Html) -> Html {
    html! { div.complete { (input) } }
}

/// The Enter key does what the first button of a form does.
pub fn default_button() -> Html {
    html! { button.default name="do" value=(Button::Save) tabindex="-1" aria-hidden="true" { "Save" } }
}

/// The problem of a form, unless [`tags`] shows it.
pub fn message(problem: Option<&Problem>) -> Html {
    html! {
        @if let Some(Problem::Other(message)) = problem { div.error role="alert" { (message) } }
    }
}

/// The field for tags. It can offer to create those that don't exist.
pub fn tags(label: &str, help: &str, typed: &str, problem: Option<&Problem>) -> Html {
    let field = field(
        "tags",
        label,
        help,
        completed(html! {
            input id="tags" name="tags" value=(typed) data-complete="tag" autocomplete="off"
                spellcheck="false";
        }),
    );
    html! {
        @if let Some(Problem::UnknownTags(names)) = problem {
            div.error {
                (field)
                p role="alert" {
                    "These tags don't exist: "
                    @for (i, name) in names.iter().enumerate() {
                        @if i > 0 { ", " }
                        code { (name) }
                    }
                    ". Fix them, or: "
                    button name="do" value=(Button::CreateTags) { "Create and add them" }
                }
            }
        } @else {
            (field)
        }
    }
}
