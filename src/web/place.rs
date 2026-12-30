//! Where someone is in the catalogue, and how they arrived there.
//!
//! An object can be in several tags, so nothing says which of them someone comes from.
//! The path that they followed is in the address: `/o/12?via=1-4` is object 12, reached
//! from 4, itself reached from 1.
//!
//! # Checking the path
//!
//! The address only remembers a path that existed when the link was made. Since then, a
//! tag can have been removed, by the person who is looking or by someone else, and anyone
//! can write any address. The breadcrumb would then say that the object is somewhere it
//! isn't. So the path is checked each time that a page is shown, and ignored as a whole if
//! one step doesn't lead to the next: without that step, it would be a path that nobody
//! followed.
//!
//! A step leads to the next one if its page lists it (see `inside` in `pages/object.rs`):
//!
//! - tags and queries are only listed by what directly contains them, as in the sidebar,
//!   so they must be a *child* of the step before;
//! - tags list their bookmarks at any depth, so these only have to be *under* it.
//!   Requiring a child would lose the path right after following a link. Queries only
//!   list their results, but the same rule is used for them, to keep it simple.
//!
//! This never refuses a path that was just followed, because each link adds one step, from
//! a page that lists the next object. The links that go up, like those of the breadcrumb,
//! only keep the beginning of a path, which is a path too. If the pages list something
//! else one day, `View::is_path` has to follow.

use std::fmt;

use axum::{
    extract::{FromRequestParts, Path, Query},
    http::request::Parts,
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::model::Id;

/// Longer paths lose their beginning.
const MAX_STEPS: usize = 20;

/// Objects that were followed one after the other, without repetition.
#[derive(Clone, Default, Deserialize)]
#[serde(from = "String")]
pub struct Trail(Vec<Id>);

impl Trail {
    pub fn ids(&self) -> &[Id] {
        &self.0
    }

    /// The trail to something found at the end of this one. If it's already a step,
    /// this goes back there.
    pub fn down_to(&self, id: Id) -> Self {
        if self.0.contains(&id) {
            self.back_to(id)
        } else {
            self.clone()
        }
    }

    /// The trail to one of the steps, or an empty one if it isn't a step.
    pub fn back_to(&self, id: Id) -> Self {
        let position = self.0.iter().position(|step| *step == id);
        Self(self.0[..position.unwrap_or(0)].to_vec())
    }
}

impl FromIterator<Id> for Trail {
    fn from_iter<T: IntoIterator<Item = Id>>(ids: T) -> Self {
        let mut steps = vec![];
        for id in ids {
            if !steps.contains(&id) {
                steps.push(id);
            }
            if steps.len() > MAX_STEPS {
                steps.remove(0);
            }
        }
        Self(steps)
    }
}

/// As in addresses. What isn't a number is ignored: a page is more useful than an error.
impl From<String> for Trail {
    fn from(text: String) -> Self {
        text.split('-').filter_map(|id| id.parse().ok()).collect()
    }
}

/// `From<String>` does the opposite.
impl fmt::Display for Trail {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let ids: Vec<_> = self.0.iter().map(Id::to_string).collect();
        f.write_str(&ids.join("-"))
    }
}

/// An object, and the path to it. Read from the address of the page.
#[derive(Clone)]
pub struct Place {
    pub id: Id,
    /// Without the object itself.
    pub via: Trail,
}

/// Without a path.
impl From<Id> for Place {
    fn from(id: Id) -> Self {
        Self {
            id,
            via: Trail::default(),
        }
    }
}

#[derive(Deserialize)]
struct Parameters {
    #[serde(default)]
    via: Trail,
}

impl<S: Send + Sync> FromRequestParts<S> for Place {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, site: &S) -> Result<Self, Response> {
        let Path(id) = Path::<Id>::from_request_parts(parts, site)
            .await
            .map_err(IntoResponse::into_response)?;
        let Query(Parameters { via }) = Query::from_request_parts(parts, site)
            .await
            .map_err(IntoResponse::into_response)?;
        Ok(Self {
            id,
            via: via.down_to(id),
        })
    }
}
