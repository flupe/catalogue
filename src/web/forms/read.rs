//! Understanding what was typed in a form.

use std::fmt;

use maud::{Html, html};
use url::Url;

use super::{Fields, See};
use crate::{
    editor::Editor,
    error::Error,
    formula::{Formula, SyntaxError},
    model::{Content, Id, Key, Kind, Name, Object, Person},
    web::pages::syntax_error,
};

/// What is wrong in a form, to explain when showing it again.
pub enum Problem {
    /// The form offers to create them.
    UnknownTags(Vec<String>),
    Other(Html),
}

impl Problem {
    pub fn new(message: impl fmt::Display) -> Self {
        Self::Other(html! { (message.to_string()) })
    }

    /// Someone else changed the object while the form was open. `differences` is what
    /// it contains now, where that isn't what was typed.
    pub fn changed(differences: &[(&str, String)]) -> Self {
        Self::Other(html! {
            p {
                "Nothing was saved yet, because this was changed after you opened the form. "
                @if differences.is_empty() {
                    "It's now the same as what you typed."
                } @else {
                    "What you typed is still below. Saving again will replace these:"
                }
            }
            @if !differences.is_empty() {
                dl.current {
                    @for (label, current) in differences {
                        dt { (label) }
                        dd { @if current.is_empty() { "(empty)" } @else { (current) } }
                    }
                }
            }
        })
    }

    pub fn syntax(formula: &str, error: &SyntaxError) -> Self {
        Self::Other(syntax_error(formula, error))
    }
}

/// Why a form didn't work.
pub enum Failure {
    Problem(Problem),
    /// This has nothing to do with what was typed.
    Error(Error),
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

impl<E: Into<Error>> From<E> for Failure {
    fn from(error: E) -> Self {
        match error.into() {
            Error::Invalid(message) => Self::Problem(Problem::new(message)),
            error => Self::Error(error),
        }
    }
}

/// The result of reading a field that doesn't depend on the database.
type Read<T> = std::result::Result<T, Problem>;

impl Fields {
    /// The object to add, from the form of its kind.
    pub fn new_object(&self, editor: &Editor, kind: Kind) -> std::result::Result<Object, Failure> {
        let content = match kind {
            Kind::Bookmark => Content::Bookmark { url: self.url()? },
            Kind::Tag => Content::Tag { key: self.key()? },
            Kind::Query => {
                let formula = editor.viewer.parse(&self.formula)?;
                self.query(formula.map_err(|error| Problem::syntax(&self.formula, &error))?)?
            }
        };
        Ok(self.with_content(editor, content)?)
    }

    /// The new version of `old`, from the form to edit it.
    pub fn edited_object(
        &self,
        editor: &Editor,
        old: &Object,
    ) -> std::result::Result<Object, Failure> {
        // If a formula was left alone, keep it even if it's broken: something that it
        // mentions may be in the trash.
        if let Content::Query { formula, .. } = &old.content
            && editor.viewer.display(formula)?.text == self.formula
        {
            return Ok(self.with_content(editor, self.query(formula.clone())?)?);
        }
        self.new_object(editor, old.kind())
    }

    fn query(&self, formula: Formula) -> Read<Content> {
        Ok(Content::Query {
            key: self.key()?,
            formula,
            open: self.open,
        })
    }

    fn with_content(&self, editor: &Editor, content: Content) -> Read<Object> {
        let owner = self.owner(editor)?;
        let mut readers = self.readers()?;
        readers.retain(|person| *person != owner);
        Ok(Object {
            title: self.title.trim().to_owned(),
            // Browsers send line breaks as \r\n.
            description: self.description.replace('\r', "").trim().to_owned(),
            owner,
            readers,
            creator: editor.name.to_owned(),
            created: editor.viewer.today,
            content,
        })
    }

    pub fn url(&self) -> Read<Url> {
        self.url.trim().parse().map_err(|_| {
            Problem::new("this address isn't valid; it should look like https://example.org")
        })
    }

    fn key(&self) -> Read<Key> {
        self.key.trim().parse().map_err(Problem::new)
    }

    fn owner(&self, editor: &Editor) -> Read<Person> {
        if self.owner.is_empty() {
            Ok(editor.viewer.person.clone())
        } else {
            self.owner.parse().map_err(Problem::new)
        }
    }

    pub fn readers(&self) -> Read<Vec<Person>> {
        let mut people = self.people.split_whitespace();
        match self.see {
            See::People => people
                .map(|person| person.parse().map_err(Problem::new))
                .collect(),
            // Ignoring them could show the object to more people than intended.
            _ if people.next().is_some() => Err(Problem::new(
                "you listed people who can see it, but chose another option: choose \
                 \"Its owner and\", or empty the list",
            )),
            See::Owner => Ok(vec![]),
            See::Signed => Ok(vec![Person::SignedUsers]),
            See::Public => Ok(vec![Person::Public]),
        }
    }
}

/// What was typed as tags.
pub struct Tags {
    pub known: Vec<Id>,
    /// Those to create, without repetition.
    pub unknown: Vec<(Person, Key)>,
}

impl Tags {
    /// Unknown tags are a problem, unless their creation was accepted.
    pub fn read(editor: &Editor, fields: &Fields) -> std::result::Result<Self, Failure> {
        let viewer = editor.viewer;
        let (mut known, mut unknown, mut unknown_words) = (vec![], vec![], vec![]);
        let words = fields.tags.split(',').map(str::trim);
        for word in words.filter(|word| !word.is_empty()) {
            let name: Name = word.parse().map_err(Problem::new)?;
            if let Some(id) = viewer.find(&name)? {
                known.push(id);
                continue;
            }
            let new = (name.owner.unwrap_or(viewer.person.clone()), name.key);
            if !unknown.contains(&new) {
                unknown.push(new);
                unknown_words.push(word.to_owned());
            }
        }
        if !unknown.is_empty() && !fields.creates_tags() {
            return Err(Problem::UnknownTags(unknown_words).into());
        }
        Ok(Self { known, unknown })
    }
}
