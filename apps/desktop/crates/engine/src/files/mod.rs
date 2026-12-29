//! Finding files and folders, and describing them.

mod facts;
mod find;
mod index;
mod news;
mod places;
pub use facts::{Facts, facts};
pub use find::{Want, find};
pub use index::{build_index, endings, leave_out};
pub use news::{Changed, Mark, catch_up, due, stale};
pub use places::{Place, newest};
pub use crate::os::files::{BIN, empty_trash, places, recent, thumbnail, trash};

use crate::{dirs, os, search};

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: String,
    pub name: String,
    pub dir: bool,
}

impl Item {
    pub fn new(path: String, dir: bool) -> Item {
        let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
        Item { path, name, dir }
    }

    /// The folder it is in, written short.
    pub fn place(&self) -> String {
        dirs::short(self.path.rsplit_once('/').map_or("/", |p| if p.0.is_empty() { "/" } else { p.0 }))
    }
}

/// Whether two paths or names are the same to this system.
fn same(a: &str, b: &str) -> bool {
    a == b || (cfg!(windows) && a.len() == b.len() && a.to_lowercase() == b.to_lowercase())
}

/// Whether a path is this folder or in it. Everything is in "/".
fn within(path: &str, top: &str) -> bool {
    let top = top.trim_end_matches('/');
    top.is_empty() || path.is_char_boundary(top.len()) && path.len() >= top.len() && same(&path[..top.len()], top) && matches!(path.as_bytes().get(top.len()), None | Some(b'/'))
}

/// What a folder holds: folders first, then by name.
pub fn list(dir: &str, hidden: bool) -> Vec<Item> {
    if let Some(v) = (dir == "/").then(os::files::top).flatten() {
        return v;
    }
    let Ok(l) = std::fs::read_dir(dirs::native(dir)) else { return Vec::new() };
    let mut v: Vec<(bool, String, Item)> = l
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            if !hidden && os::files::hidden(&e, &name) {
                return None;
            }
            let dir = e.path().is_dir();
            Some((!dir, natural(&name), Item { path: dirs::text(&e.path()), name, dir }))
        })
        .collect();
    v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    v.into_iter().map(|i| i.2).collect()
}

/// A key that puts "file 9" before "file 10".
fn natural(s: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in search::fold(s).chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                out += &format!("{:0>12}", digits.trim_start_matches('0'));
                digits.clear();
            }
            out.push(c);
        }
    }
    out
}

/// Said the way people do: "3.4 MB".
pub fn size(n: u64) -> String {
    let mut v = n as f64;
    for u in ["bytes", "KB", "MB", "GB", "TB"] {
        if v < 1000.0 || u == "TB" {
            return match u {
                "bytes" if n == 1 => "1 byte".into(),
                "bytes" => format!("{n} bytes"),
                _ if v < 10.0 => format!("{v:.1} {u}"),
                _ => format!("{v:.0} {u}"),
            };
        }
        v /= 1000.0;
    }
    String::new()
}
