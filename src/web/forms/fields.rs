//! What the forms contain, as text. `read.rs` finds what it means.

use std::fmt;

use serde::Deserialize;

use crate::{
    error::Result,
    model::{Content, Id, Object, Person},
    viewer::Viewer,
};

/// The contents of a form, as typed, so that nothing is lost when it's shown again
/// with an error. The same type serves for all kinds of objects, which each use some
/// of the fields.
///
/// The address of a new form can contain some of them, to fill it: `/add?url=...`.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub url: String,
    pub title: String,
    pub key: String,
    pub formula: String,
    pub open: bool,
    /// Names, separated by spaces.
    pub tags: String,
    pub description: String,
    /// Like `u:lucas`. If it's empty, whoever fills the form.
    pub owner: String,
    pub see: See,
    /// If `see` is `People`: persons, separated by spaces.
    pub people: String,
    /// The button that was used.
    #[serde(rename = "do")]
    pub button: Button,
    /// Was the creation of unknown tags already accepted, in a previous form?
    pub create: bool,
}

/// Who can see an object, in addition to its owner.
#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum See {
    Owner,
    #[default]
    Signed,
    Public,
    People,
}

/// As in the forms.
impl fmt::Display for See {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Owner => "owner",
            Self::Signed => "signed",
            Self::Public => "public",
            Self::People => "people",
        })
    }
}

/// The buttons that send a form.
#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(from = "String")]
pub enum Button {
    #[default]
    Save,
    /// Shows the results of a query, without saving it.
    Preview,
    /// Saves, and creates the tags that don't exist.
    CreateTags,
    /// Adds a bookmark even if its address is already there.
    Separate,
    /// Tags this bookmark, instead of adding one with the same address.
    AddTagsTo(Id),
}

impl From<String> for Button {
    fn from(text: String) -> Self {
        match text.as_str() {
            "preview" => Self::Preview,
            "create" => Self::CreateTags,
            "separate" => Self::Separate,
            text => match text.strip_prefix("use-").map(str::parse) {
                Some(Ok(id)) => Self::AddTagsTo(id),
                _ => Self::Save,
            },
        }
    }
}

/// As in the forms. `From<String>` does the opposite.
impl fmt::Display for Button {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Save => f.write_str("save"),
            Self::Preview => f.write_str("preview"),
            Self::CreateTags => f.write_str("create"),
            Self::Separate => f.write_str("separate"),
            Self::AddTagsTo(id) => write!(f, "use-{id}"),
        }
    }
}

impl Fields {
    /// To edit this object.
    pub fn of_object(viewer: &Viewer, object: &Object) -> Result<Self> {
        let mut fields = Self {
            title: object.title.clone(),
            key: object.key().map(ToString::to_string).unwrap_or_default(),
            description: object.description.clone(),
            owner: object.owner.to_string(),
            ..Self::default()
        };
        match &object.content {
            Content::Bookmark { url } => fields.url = url.to_string(),
            Content::Tag { .. } => {}
            Content::Query { formula, open, .. } => {
                fields.formula = viewer.display(formula)?.text;
                fields.open = *open;
            }
        }
        fields.see = match object.readers[..] {
            [] => See::Owner,
            [Person::SignedUsers] => See::Signed,
            [Person::Public] => See::Public,
            _ => {
                let people: Vec<_> = object.readers.iter().map(Person::to_string).collect();
                fields.people = people.join(" ");
                See::People
            }
        };
        Ok(fields)
    }

    /// Can we create the tags that don't exist?
    pub fn creates_tags(&self) -> bool {
        self.create || self.button == Button::CreateTags
    }
}
