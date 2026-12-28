//! Formulas, with colors and links. Without them, the text is the same as the one of
//! [`Formula::display`], except for the spaces.

use std::collections::HashMap;

use maud::{Html, html};

use super::{icon::icon, owner_color, person};
use crate::{
    error::Result,
    formula::{Condition, Expr, Formula},
    model::{Id, Kind, Object, Person},
    store::Entry,
    viewer::Viewer,
    web::address,
};

/// Longer parts, in characters, have each of their conditions on its own line.
const MAX_LINE: usize = 60;

/// The formula of a query, for someone who can see all that it mentions.
pub fn formula(viewer: &Viewer, formula: &Formula) -> Result<Html> {
    let mut mentions = HashMap::new();
    for id in formula.mentions() {
        mentions.extend(viewer.get(id)?.map(|entry| (id, entry)));
    }
    let writer = Writer { viewer, mentions };
    Ok(html! { div.formula { (writer.write(formula)?) } })
}

struct Writer<'a> {
    viewer: &'a Viewer<'a>,
    /// The tags and queries in the formula.
    mentions: HashMap<Id, Entry>,
}

impl Writer<'_> {
    fn write(&self, formula: &Formula) -> Result<Html> {
        let operator = match formula {
            Expr::Is(condition) => return self.condition(condition),
            Expr::Not(a) => {
                return Ok(html! { span.operator { "not" } " " (self.inside(formula, a)?) });
            }
            Expr::And(..) => "and",
            Expr::Or(..) => "or",
        };
        let is_long = self.is_long(formula);
        Ok(html! {
            @for (i, operand) in operands(formula).into_iter().enumerate() {
                @let line = html! {
                    @if i > 0 { " " span.operator { (operator) } " " }
                    (self.inside(formula, operand)?)
                };
                @if is_long { div { (line) } } @else { (line) }
            }
        })
    }

    /// Writes a part of `parent`, with parentheses if it needs them.
    fn inside(&self, parent: &Formula, part: &Formula) -> Result<Html> {
        let text = self.write(part)?;
        let needs_parentheses = match (parent, part) {
            (_, Expr::Is(_) | Expr::Not(_)) | (Expr::Or(..), Expr::And(..)) => false,
            (_, Expr::And(..) | Expr::Or(..)) => true,
        };
        Ok(html! {
            @if needs_parentheses { "(" }
            @if self.is_long(part) && matches!(part, Expr::And(..) | Expr::Or(..)) {
                div.nested { (text) }
            } @else {
                (text)
            }
            @if needs_parentheses { ")" }
        })
    }

    fn is_long(&self, formula: &Formula) -> bool {
        let name = |id| self.mentions.get(&id)?.object.full_name();
        formula.display(name).chars().count() > MAX_LINE
    }

    fn condition(&self, condition: &Condition) -> Result<Html> {
        Ok(html! {
            span.condition {
                span.field { (condition.field()) ":" }
                @match condition {
                    Condition::Under(id) | Condition::Child(id) => (self.mention(*id)?),
                    Condition::Kind(kind) => (kind_name(*kind)),
                    Condition::Url(prefix) => (prefix),
                    Condition::Before(when) | Condition::After(when) => (when),
                    Condition::CreatedBy(user) => (self.person(&Person::User(user.clone()))?),
                    Condition::OwnedBy(person) | Condition::ReadableBy(person) => (self.person(person)?),
                }
            }
        })
    }

    /// The name of a tag or query. The owner is a link to their home, as elsewhere.
    fn mention(&self, id: Id) -> Result<Html> {
        let Some(Entry { object, .. }) = self.mentions.get(&id) else {
            return Ok(html! { "(unknown)" });
        };
        let Object { title, owner, .. } = object;
        Ok(html! {
            span.bubble {
                (icon(object.kind()))
                span class=(owner_color(owner)) { (person(self.viewer, owner)?) "/" }
                @if let Some(key) = object.key() {
                    a href=(address::object(&id.into())) title=(title) { (key) }
                }
            }
        })
    }

    fn person(&self, someone: &Person) -> Result<Html> {
        Ok(html! { span class=(owner_color(someone)) { (person(self.viewer, someone)?) } })
    }
}

fn kind_name(kind: Kind) -> Html {
    html! { span class={ "kind " (kind) } { (icon(kind)) (kind) } }
}

/// What a series of `and`, or of `or`, applies to: `a and b and c` is
/// `(a and b) and c`, and gives the three of them.
fn operands(formula: &Formula) -> Vec<&Formula> {
    let mut operands = vec![];
    let mut first = formula;
    while let (Expr::And(..), Expr::And(a, b)) | (Expr::Or(..), Expr::Or(a, b)) = (formula, first) {
        operands.push(&**b);
        first = a;
    }
    operands.push(first);
    operands.reverse();
    operands
}
