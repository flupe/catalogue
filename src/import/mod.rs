//! Adds the bookmarks of a browser.

mod file;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use url::Url;

use crate::{
    editor::{Editor, is_web},
    error::Result,
    model::{Content, Id, Key, Kind, Object, Person},
};
pub use file::{Found, read};

/// Where the bookmarks go.
pub struct Import<'a> {
    pub editor: &'a Editor<'a>,
    /// The tags that will contain everything.
    pub inside: Vec<Id>,
    /// Who can see the new bookmarks and tags, besides the person who adds them.
    pub readers: Vec<Person>,
    /// The tags made from folders, or already there, by path.
    made: HashMap<Vec<Key>, Id>,
    /// The names of these tags.
    used: HashSet<Key>,
    /// The bookmarks of the file, by address.
    bookmarks: HashMap<Url, Id>,
}

impl<'a> Import<'a> {
    pub fn new(editor: &'a Editor, inside: Vec<Id>, readers: Vec<Person>) -> Self {
        Self {
            editor,
            inside,
            readers,
            made: HashMap::new(),
            used: HashSet::new(),
            bookmarks: HashMap::new(),
        }
    }

    /// Adds these bookmarks, except those that aren't web pages. If one is already
    /// there, only tags it. If `with_folders`, their folders and tags become tags.
    pub fn add(&mut self, bookmarks: &[Found], with_folders: bool) -> Result<()> {
        for found in bookmarks {
            let Some(url) = web_address(found) else {
                continue;
            };
            let id = match self.bookmarks.get(&url) {
                Some(id) => *id,
                None => self.bookmark(found, &url)?,
            };
            self.bookmarks.insert(url, id);
            let mut tags = vec![];
            if with_folders {
                if !found.folders.is_empty() {
                    let path: Vec<_> = found.folders.iter().map(String::as_str).collect();
                    tags.push(self.folder(&path)?);
                }
                for tag in &found.tags {
                    tags.push(self.folder(&[tag])?);
                }
            }
            if tags.is_empty() {
                tags.clone_from(&self.inside);
            }
            for tag in tags {
                self.editor.tag(tag, id)?;
            }
        }
        Ok(())
    }

    /// Adds a bookmark, unless there is already one with this address.
    fn bookmark(&self, found: &Found, url: &Url) -> Result<Id> {
        if let Some(existing) = self.editor.viewer.at_address(url).first() {
            return Ok(existing.id);
        }
        let today = self.editor.viewer.today;
        let title = if found.title.is_empty() {
            url.to_string()
        } else {
            found.title.clone()
        };
        let bookmark = Object {
            created: found.added.unwrap_or(today).min(today),
            ..self.object(title, Content::Bookmark { url: url.clone() })
        };
        self.editor.add(&bookmark, &found.description)
    }

    fn object(&self, title: String, content: Content) -> Object {
        Object {
            title,
            owner: self.editor.viewer.person.clone(),
            readers: self.readers.clone(),
            creator: self.editor.name.to_owned(),
            created: self.editor.viewer.today,
            content,
        }
    }

    /// The tag for a folder. If this person already has one with this name, uses it
    /// and leaves it where it is. So importing the same file again changes nothing.
    fn folder(&mut self, path: &[&str]) -> Result<Id> {
        let keys: Vec<_> = path.iter().map(|name| key(name)).collect();
        if let Some(id) = self.made.get(&keys) {
            return Ok(*id);
        }
        let (title, parents) = path.split_last().expect("a folder has a name");
        let parents = if parents.is_empty() {
            self.inside.clone()
        } else {
            vec![self.folder(parents)?]
        };
        let mut names = names(&keys);
        let id = loop {
            let key = names.next().expect("there is always another name");
            // Another folder can have the same name, elsewhere.
            if key == Key::home() || self.used.contains(&key) {
                continue;
            }
            let owner = &self.editor.viewer.person;
            let id = match self.editor.named(owner, &key) {
                Some(id) if self.editor.get(id)?.kind() == Kind::Tag => id,
                Some(_) => continue,
                None => {
                    let title = if title.is_empty() { "Folder" } else { title };
                    let content = Content::Tag { key: key.clone() };
                    let id = (self.editor).add(&self.object(title.to_owned(), content), "")?;
                    for parent in parents {
                        self.editor.tag(parent, id)?;
                    }
                    id
                }
            };
            self.used.insert(key);
            break id;
        };
        self.made.insert(keys, id);
        Ok(id)
    }
}

/// The address of a bookmark, unless it isn't one of a web page: browsers also have
/// scripts, or pages of their own.
pub fn web_address(found: &Found) -> Option<Url> {
    let url = found.url.parse::<Url>().ok()?;
    is_web(url.as_str()).then_some(url)
}

/// The name of a tag for a folder: "Sci-fi & more" gives `sci-fi-more`.
fn key(folder: &str) -> Key {
    let words = folder.split(|c: char| !(c.is_alphanumeric() || "_.#".contains(c)));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    (words.join("-").parse()).unwrap_or_else(|_| "folder".parse().expect("this is a valid name"))
}

/// The names to try for a folder: `news`, then `work-news` after the folder that
/// contains it, then `news-2`, `news-3`...
fn names(path: &[Key]) -> impl Iterator<Item = Key> + use<> {
    let (key, parents) = path.split_last().expect("a folder has a name");
    let with_parent = parents.last().map(|parent| format!("{parent}-{key}"));
    let short = key.to_string();
    let key = key.clone();
    let numbered = (2..).map(move |i| format!("{key}-{i}"));
    let names = [short].into_iter().chain(with_parent);
    (names.chain(numbered)).map(|name| name.parse().expect("made of valid names"))
}
