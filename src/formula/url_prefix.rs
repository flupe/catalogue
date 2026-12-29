//! The addresses in formulas.

use std::fmt;

use url::Url;

/// What follows `url:`, a domain and the start of a path: `github.com/sqlite`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UrlPrefix {
    pub(crate) host: String,
    /// Without a final slash.
    pub(crate) path: String,
}

impl UrlPrefix {
    /// The protocol must not be given, because it's ignored. The path can contain one.
    pub(super) fn parse(s: &str) -> Option<Self> {
        if (s.split_once("://")).is_some_and(|(before, _)| !before.contains('/')) {
            return None;
        }
        // `Url` can't do without one.
        let url = Url::parse(&format!("https://{s}")).ok()?;
        Some(Self {
            host: url.host_str()?.to_owned(),
            path: path_and_query(&url).trim_end_matches('/').to_owned(),
        })
    }

    /// Is it this domain, or a subdomain?
    pub fn matches_host(&self, host: &str) -> bool {
        host.strip_suffix(&self.host)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    }

    /// Accepts subdomains, and cuts paths between segments only: `github.com/sqlite`
    /// doesn't match `github.com/sqlitebrowser`.
    pub fn matches(&self, url: &Url) -> bool {
        self.matches_host(url.host_str().unwrap_or_default())
            && path_and_query(url)
                .strip_prefix(&self.path)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
    }
}

fn path_and_query(url: &Url) -> &str {
    &url[url::Position::BeforePath..url::Position::AfterQuery]
}

impl fmt::Display for UrlPrefix {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { host, path } = self;
        if path.contains(['(', ')']) {
            write!(f, "\"{host}{path}\"")
        } else {
            write!(f, "{host}{path}")
        }
    }
}
