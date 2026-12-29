//! File types: names, icons, and which applications open them.

use crate::os::types::globs;
pub use crate::os::types::{describe, generic_icon, icons_of, is_a, opener, openers};

/// Just bytes: what is said of a file nothing is known about.
pub const UNKNOWN: &str = "application/octet-stream";

/// The type of a file by its name.
pub fn of(name: &str) -> &'static str {
    let name = name.rsplit('/').next().unwrap_or(name);
    let g = globs();
    if let Some(m) = g.get(&format!("={name}")) {
        return m;
    }
    let low = name.to_lowercase();
    // The shared list has no word for these, or takes .ts for a translation.
    match low.rsplit('.').next().unwrap_or("") {
        "ts" | "tsx" | "mts" | "cts" => return "text/x-typescript",
        "jsx" => return "text/javascript",
        "vue" | "svelte" | "astro" => return "text/html",
        // Also a template for formulas, which nobody has.
        "otf" => return "font/otf",
        _ => {}
    }
    // The longest ending wins: tar.gz before gz.
    let mut rest = low.as_str();
    while let Some((_, e)) = rest.split_once('.') {
        if let Some(m) = g.get(e) {
            return m;
        }
        rest = e;
    }
    UNKNOWN
}

/// Every ending that has a type, with it.
pub fn endings() -> impl Iterator<Item = (&'static str, &'static str)> {
    globs().keys().filter(|g| !g.starts_with('=')).map(|end| (end.as_str(), of_ending(end)))
}

/// The type of names that end so.
pub fn of_ending(end: &str) -> &'static str {
    of(&format!("a.{end}"))
}

pub fn is_text(mime: &str) -> bool {
    mime.starts_with("text/") || is_a(mime, "text/plain") || is_a(mime, "application/xml")
}

