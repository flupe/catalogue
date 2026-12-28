//! Who is asking, and how to answer them.

use std::{convert::Infallible, sync::Arc};

use axum::{
    extract::FromRequestParts,
    http::{Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
};
use axum_login::AuthSession;
use jiff::ZonedDateTime;
use rusqlite::Transaction;

use super::{
    Site,
    actions::Stop,
    address,
    login::Login,
    pages::{self, Header, Page},
    suggestions::Suggestions,
};
use crate::{
    editor::Editor,
    error::{Error, Result},
    model::Person,
    viewer::Viewer,
};

/// Someone who asks for a page.
pub struct Visitor {
    site: Arc<Site>,
    header: Header,
    /// Address of the site for this person, like `https://catalogue.example.org`.
    pub site_url: String,
}

impl FromRequestParts<Arc<Site>> for Visitor {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        site: &Arc<Site>,
    ) -> std::result::Result<Self, Infallible> {
        // It's only there if a login is possible.
        let user = match parts.extensions.get::<AuthSession<Login>>() {
            Some(session) => session.user().await,
            None => None,
        };
        // Other methods change something, and can't be repeated by going back there.
        let address = match parts.method {
            Method::GET => parts.uri.to_string(),
            _ => "/".to_owned(),
        };
        let site_url = match &site.url {
            Some(url) => url.origin().ascii_serialization(),
            // Without a login, the site is only used directly, so this is right.
            None => {
                let host = parts.headers.get(header::HOST);
                let host = host.and_then(|host| host.to_str().ok());
                format!("http://{}", host.unwrap_or_default())
            }
        };
        Ok(Self {
            site_url,
            site: site.clone(),
            header: Header {
                person: user.map_or(site.default_viewer.clone(), |user| Person::User(user.name)),
                home: None,
                can_login: site.can_login,
                address,
            },
        })
    }
}

impl Visitor {
    /// Are they logged in?
    pub fn is_user(&self) -> bool {
        self.header.person.is_user()
    }

    /// Answers with a page, made from what this person can see.
    pub async fn show(
        &self,
        page: impl FnOnce(&Viewer) -> Result<Page> + Send + 'static,
    ) -> Response {
        self.show_with(StatusCode::OK, page).await
    }

    /// The same, for a page that is only useful to someone who is logged in.
    pub async fn show_to_user(
        &self,
        page: impl FnOnce(&Editor) -> Result<Page> + Send + 'static,
    ) -> Response {
        if self.header.person.is_user() || !self.site.can_login {
            self.show(|viewer| page(&Editor::new(viewer)?)).await
        } else {
            Redirect::to(&address::login(&self.header.address)).into_response()
        }
    }

    async fn show_with(
        &self,
        status: StatusCode,
        page: impl FnOnce(&Viewer) -> Result<Page> + Send + 'static,
    ) -> Response {
        let mut header = self.header.clone();
        let work = move |db: &Transaction| {
            let viewer = Viewer::new(db, header.person.clone(), ZonedDateTime::now().date())?;
            let page = page(&viewer)?;
            header.home = viewer.own_home()?;
            let tree = (page.path.as_ref()).map(|path| pages::tree(&viewer, path));
            let tree = tree.transpose()?;
            let suggestions = (viewer.person.is_user()).then(|| Suggestions::new(&viewer));
            let suggestions = suggestions.transpose()?;
            Ok(page.render(&header, suggestions.as_ref(), tree.as_ref()))
        };
        match self.site.db.read(work).await {
            Ok(html) => (status, html).into_response(),
            Err(error) => self.failed(&error),
        }
    }

    /// Changes something, then goes to the address that `action` returns. If it
    /// doesn't return one, nothing is changed.
    pub async fn change(
        &self,
        action: impl FnOnce(&Editor) -> std::result::Result<String, Stop> + Send + 'static,
    ) -> Response {
        let person = self.header.person.clone();
        if !person.is_user() {
            return self.message(
                StatusCode::FORBIDDEN,
                "Nothing was saved, because you aren't logged in. Log in from another tab, then \
                 come back here and reload the page to send it again.",
            );
        }
        let work = move |db: &Transaction| {
            let viewer = Viewer::new(db, person, ZonedDateTime::now().date())?;
            action(&Editor::new(&viewer)?)
        };
        match self.site.db.write(work).await {
            Ok(address) => Redirect::to(&address).into_response(),
            Err(Stop::Page(status, page)) => self.show_with(status, |_| Ok(page)).await,
            Err(Stop::Error(error)) => self.failed(&error),
        }
    }

    pub fn failed(&self, error: &Error) -> Response {
        let (status, text) = match error {
            // We never say which.
            Error::NotFound => (
                StatusCode::NOT_FOUND,
                "This page doesn't exist, or you can't see it.",
            ),
            Error::Invalid(message) => (StatusCode::BAD_REQUEST, message.as_str()),
            Error::Busy(_) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "The site is too busy. Try again in a moment.",
            ),
            Error::Database(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong. The details are in the log of the server.",
            ),
        };
        if status.is_server_error() {
            tracing::error!("{error}");
        }
        self.message(status, text)
    }

    /// A page with only a sentence. It doesn't need the database, which may be what
    /// failed.
    pub fn message(&self, status: StatusCode, text: &str) -> Response {
        (status, Page::message(text).render(&self.header, None, None)).into_response()
    }
}
