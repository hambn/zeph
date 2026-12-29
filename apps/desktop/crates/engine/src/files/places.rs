//! Where files are, and what came in lately.

use super::Item;
use crate::os;
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub path: String,
    pub icon: &'static str,
}

/// The newest file in a folder, and when it came.
pub fn newest(dir: &str) -> Option<(Item, u64)> {
    let part = |n: &str| [".part", ".crdownload", ".tmp", ".download"].iter().any(|e| n.ends_with(e));
    std::fs::read_dir(dir).ok()?.flatten().filter_map(|e| {
        let name = e.file_name().to_str()?.to_string();
        let m = e.metadata().ok()?;
        let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
        (!os::files::hidden(&e, &name) && !part(&name)).then(|| (Item { path: format!("{dir}/{name}"), name, dir: m.is_dir() }, t))
    }).max_by_key(|x| x.1)
}
