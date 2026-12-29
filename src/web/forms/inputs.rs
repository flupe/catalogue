//! Pieces of forms.

use maud::{Html, html};

use super::{Button, Problem};

/// `name` is also the id of the field, for the label. With a `help`, `control` must have
/// `aria-describedby="{name}-help"`, for screen readers.
pub fn field(name: &str, label: &str, help: &str, control: Html) -> Html {
    html! {
        div.field {
            label for=(name) { (label) }
            (control)
            @if !help.is_empty() { p.help id={ (name) "-help" } { (help) } }
        }
    }
}

/// Leaves room for the suggestions of `app.js`, under a field with `data-complete`.
pub fn completed(input: Html) -> Html {
    html! { div.complete { (input) } }
}

/// The Enter key does what the first button of a form does.
pub fn default_button() -> Html {
    html! { button.default name="do" value=(Button::Save) tabindex="-1" aria-hidden="true" { "Save" } }
}

/// The problem of a form, unless [`tags`] shows it. It has the focus, for screen readers
/// to start there.
pub fn message(problem: Option<&Problem>) -> Html {
    html! {
        @if let Some(Problem::Other(message)) = problem { div.error tabindex="-1" autofocus { (message) } }
    }
}

/// The field for tags. It can offer to create those that don't exist.
pub fn tags(help: &str, typed: &str, problem: Option<&Problem>) -> Html {
    let is_wrong = matches!(problem, Some(Problem::UnknownTags(_)));
    let described_by = match (is_wrong, help.is_empty()) {
        (true, true) => Some("tags-problem"),
        (true, false) => Some("tags-problem tags-help"),
        (false, true) => None,
        (false, false) => Some("tags-help"),
    };
    let field = field(
        "tags",
        "Tags",
        help,
        completed(html! {
            input id="tags" name="tags" value=(typed) data-complete="tag" autocomplete="off"
                spellcheck="false" aria-describedby=[described_by]
                aria-invalid=[is_wrong.then_some("true")] autofocus[is_wrong];
        }),
    );
    html! {
        @if let Some(Problem::UnknownTags(names)) = problem {
            div.error {
                (field)
                p id="tags-problem" {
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
