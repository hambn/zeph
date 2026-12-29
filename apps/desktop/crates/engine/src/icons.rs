//! Finding the image file for an icon name.

use crate::os::icons::search;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static FOUND: Mutex<Option<HashMap<(String, u32), Option<PathBuf>>>> = Mutex::new(None);

pub fn find(name: &str, size: u32) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if Path::new(name).is_absolute() {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let key = (name.to_string(), size);
    if let Some(p) = FOUND.lock().unwrap().get_or_insert_default().get(&key) {
        return p.clone();
    }
    let hit = search(name, size);
    FOUND.lock().unwrap().get_or_insert_default().insert(key, hit.clone());
    hit
}

/// The first of several names that exists.
pub fn any(names: &[&str], size: u32) -> Option<PathBuf> {
    names.iter().find_map(|n| find(n, size))
}
