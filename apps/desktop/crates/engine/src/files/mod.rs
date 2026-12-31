//! Finding files and folders, and describing them.

mod details;
mod facts;
mod find;
#[cfg(any(windows, test))]
pub mod guest;
mod index;
mod inside;
mod keeper;
mod list;
mod news;
pub mod pdf;
mod places;
#[cfg(test)]
mod scene;
mod seen;
mod tags;
mod text;
pub use details::{has_details, keep_details, read_details};
pub use facts::{Facts, facts};
pub use find::{Ask, Found, Want, find};
pub use inside::{Hit, inside, renew};
pub use index::{Root, Roots, SET, SYSTEM, Tells, build_index, endings, leave_out};
pub use news::{Changed, Mark, catch_up, due, stale};
pub use places::{Place, newest};
pub use seen::{Sight, keep_seen, pictures_in, read_seen, seen};
pub use tags::{Tag, Tags};
pub use text::forget;
pub use crate::os::files::{BIN, asleep, empty_trash, places, recent, thumbnail, trash};

use crate::{dirs, os, search};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Processor time that helping threads took, in microseconds.
static HELPED: AtomicU64 = AtomicU64::new(0);

/// Work on a thread that nobody else counts.
fn helping<R>(job: impl FnOnce() -> R) -> R {
    let from = sys::thread_time();
    let r = job();
    HELPED.fetch_add((sys::thread_time() - from).as_micros() as u64, Relaxed);
    r
}

/// What finding files took on threads of its own so far.
pub fn helped() -> u64 {
    HELPED.load(Relaxed)
}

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

    /// What is at a path, if there is something. A file that is asleep is not
    /// looked at but believed, and a name without an ending is taken for a folder.
    pub fn at(path: &str) -> Option<Item> {
        if !asleep(path) {
            return Some(Item::new(path.into(), std::fs::metadata(path).ok()?.is_dir()));
        }
        let mut i = Item::new(path.into(), false);
        i.dir = !i.name.trim_start_matches('.').contains('.');
        Some(i)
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
