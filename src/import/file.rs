//! Reads the bookmarks that a browser exports.
//!
//! They all write the same kind of HTML, which Netscape started. A folder is an
//! `<H3>` followed by a list:
//!
//! ```html
//! <DL><p>
//!   <DT><H3>Movies</H3>
//!   <DL><p>
//!     <DT><A HREF="https://alien.org" ADD_DATE="1735084800" TAGS="space">Alien</A>
//!     <DD>A description, in some of them
//!   </DL><p>
//! </DL>
//! ```

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use scraper::{ElementRef, Html, node::Node};
use serde::{Deserialize, Serialize};

/// A bookmark in the file.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub url: String,
    /// On one line. It can be empty.
    pub title: String,
    pub description: String,
    pub added: Option<Date>,
    /// The folders that contain it, from the outermost.
    pub folders: Vec<String>,
    pub tags: Vec<String>,
}

/// Folders that only mean something to browsers, like the bookmarks bar. What they
/// contain is treated as if it was beside them.
const SPECIAL_FOLDERS: [&str; 2] = ["personal_toolbar_folder", "unfiled_bookmarks_folder"];

/// Never fails: a file of another kind contains no bookmark.
pub fn read(html: &str) -> Vec<Found> {
    let document = Html::parse_document(html);
    let mut found: Vec<Found> = vec![];
    // The name of each open list, except those of the special folders.
    let mut folders: Vec<Option<String>> = vec![];
    // The last name, until its list starts.
    let mut name = None;
    // `Html` keeps its elements in the order of the file, and closing one is only
    // interesting for lists. So compare how many lists contain each element.
    for element in document.root_element().descendent_elements() {
        match element.value().name() {
            "h3" => {
                let is_special = (SPECIAL_FOLDERS.iter()).any(|a| element.attr(a).is_some());
                name = (!is_special).then(|| one_line(element.text()));
            }
            "dl" => {
                folders.truncate(depth(element));
                folders.push(name.take());
            }
            "a" => {
                folders.truncate(depth(element));
                found.extend(bookmark(element, &folders));
            }
            // It describes what comes just before, which can also be a folder.
            "dd" if name.is_none() => {
                if let Some(last) = found.last_mut() {
                    last.description = own_text(element);
                }
            }
            _ => {}
        }
    }
    found
}

/// In how many lists it is.
fn depth(element: ElementRef) -> usize {
    let parents = element.ancestors().filter_map(ElementRef::wrap);
    parents
        .filter(|parent| parent.value().name() == "dl")
        .count()
}

fn bookmark(link: ElementRef, folders: &[Option<String>]) -> Option<Found> {
    let tags = link.attr("tags").unwrap_or_default().split(',');
    let tags = tags.map(str::trim).filter(|tag| !tag.is_empty());
    Some(Found {
        url: link.attr("href")?.trim().to_owned(),
        title: one_line(link.text()),
        description: String::new(),
        added: link.attr("add_date").and_then(date),
        folders: folders.iter().flatten().cloned().collect(),
        tags: tags.map(str::to_owned).collect(),
    })
}

/// From a number of seconds since 1970.
fn date(seconds: &str) -> Option<Date> {
    let seconds = seconds.parse().ok().filter(|&seconds| seconds > 0)?;
    let time = Timestamp::from_second(seconds).ok()?;
    Some(time.to_zoned_datetime(TimeZone::system()).date())
}

fn one_line<'a>(text: impl Iterator<Item = &'a str>) -> String {
    let text: String = text.collect();
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// Without what is in other elements, like the list of a folder.
fn own_text(element: ElementRef) -> String {
    let texts = element.children().filter_map(|child| match child.value() {
        Node::Text(text) => Some(&**text),
        _ => None,
    });
    texts.collect::<String>().trim().to_owned()
}
