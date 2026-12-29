//! How a search of the web is narrowed: to one site, or to a while.

use crate::launcher::filters::{self, Filter};

fn is_site(s: &str) -> bool {
    s.len() > 3 && s.contains('.') && !s.starts_with('.') && !s.ends_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// "site:example.org"
pub fn sure(w: &str) -> Option<Filter> {
    w.strip_prefix("site:").filter(|s| is_site(s)).map(|s| Filter::Site(s.to_lowercase()))
}

pub fn maybe(q: &str) -> Option<Filter> {
    filters::time(q).or_else(|| is_site(q).then(|| Filter::Site(q.to_string())))
}

pub fn offers() -> Vec<Filter> {
    let mut v: Vec<Filter> = filters::times().collect();
    v.extend(["github.com", "reddit.com", "stackoverflow.com", "wikipedia.org", "youtube.com"].map(|s| Filter::Site(s.into())));
    v
}
