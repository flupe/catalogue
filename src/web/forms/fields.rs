//! What the forms contain, as text. `read.rs` finds what it means.

use std::fmt;

use serde::Deserialize;

use crate::{
    error::Result,
    model::{Content, Id, Object, Person},
    store::Entry,
    viewer::Viewer,
};

/// The contents of a form, as typed, so that nothing is lost when it's shown again
/// with an error. The same type serves for all kinds of objects, which each use some
/// of the fields.
///
/// The address of a new form can contain some of them, to fill it: `/add?url=...`.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub url: String,
    pub title: String,
    pub key: String,
    pub formula: String,
    pub open: bool,
    /// Names, separated by commas.
    pub tags: String,
    /// The tags that were in this field when the form was opened: their ids, separated by
    /// spaces. Only those that were taken out since are removed, and not what someone else
    /// has added.
    pub tags_before: String,
    pub description: String,
    /// Of the object being edited, when the form was opened.
    pub version: i64,
    /// Like `~lucas`. If it's empty, whoever fills the form.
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
    pub fn of_entry(viewer: &Viewer, entry: &Entry) -> Result<Self> {
        let object = &entry.object;
        let mut fields = Self {
            version: entry.version,
            title: object.title.clone(),
            key: object.key().map(ToString::to_string).unwrap_or_default(),
            description: viewer.description(entry)?,
            owner: object.owner.to_string(),
            ..Self::default()
        };
        let tags = viewer.tags_of(entry.id).into_iter();
        let (names, ids): (Vec<_>, Vec<_>) = tags
            .filter(|tag| viewer.can_change(&tag.object))
            .filter_map(|tag| Some((viewer.shortest_name(tag)?, tag.id.to_string())))
            .unzip();
        (fields.tags, fields.tags_before) = (names.join(", "), ids.join(" "));
        match &object.content {
            Content::Bookmark { url } => fields.url = url.to_string(),
            Content::Tag { .. } => {}
            Content::Query { formula, open, .. } => {
                fields.formula = viewer.display(formula).text;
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

    /// Proposes to show the object to those who can see this tag, besides `me`.
    pub fn see_like(&mut self, tag: &Object, me: &Person) {
        let mut people = tag.readers.clone();
        people.push(tag.owner.clone());
        people.retain(|person| person != me);
        self.see = if people.contains(&Person::Public) {
            See::Public
        } else if people.contains(&Person::SignedUsers) {
            See::Signed
        } else if people.is_empty() {
            See::Owner
        } else {
            let people: Vec<_> = people.iter().map(Person::to_string).collect();
            self.people = people.join(" ");
            See::People
        };
    }

    /// What is different in `current`, with the label of each field.
    pub fn differences(&self, current: &Self) -> Vec<(&'static str, String)> {
        let open = |fields: &Self| if fields.open { "yes" } else { "no" }.to_owned();
        let see = |fields: &Self| match fields.see {
            See::Owner => "only its owner".to_owned(),
            See::Signed => "everyone signed in".to_owned(),
            See::Public => "everyone".to_owned(),
            See::People => format!("its owner and {}", fields.people),
        };
        [
            ("Address", self.url.clone(), current.url.clone()),
            ("Title", self.title.clone(), current.title.clone()),
            ("Name", self.key.clone(), current.key.clone()),
            ("Formula", self.formula.clone(), current.formula.clone()),
            (
                "Its results also belong to its tags",
                open(self),
                open(current),
            ),
            ("Description", self.description(), current.description()),
            ("Owner", self.owner.clone(), current.owner.clone()),
            ("Who can see it", see(self), see(current)),
        ]
        .into_iter()
        .filter(|(_, typed, current)| typed != current)
        .map(|(label, _, current)| (label, current))
        .collect()
    }

    /// As it's saved.
    pub fn description(&self) -> String {
        // Browsers send line breaks as \r\n.
        self.description.replace('\r', "").trim().to_owned()
    }

    /// Was this tag in the form when it was opened?
    pub fn had_tag(&self, tag: Id) -> bool {
        let mut ids = self.tags_before.split(' ').filter_map(|id| id.parse().ok());
        ids.any(|id: Id| id == tag)
    }

    /// Can we create the tags that don't exist?
    pub fn creates_tags(&self) -> bool {
        self.create || self.button == Button::CreateTags
    }
}
