//! What a file is and holds.

use super::tags::{self, Tags};
use super::{Item, list, text};
use crate::{dirs, mime, os};
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub size: u64,
    pub modified: u64,
    pub created: u64,
    pub mime: String,
    pub kind: String,
    pub link: Option<String>,
    /// For a folder: how many things are in it, and the first of them.
    pub count: usize,
    pub inside: Vec<Item>,
    pub pixels: Option<(usize, usize)>,
    pub lines: usize,
    pub text: String,
    /// What it says about itself.
    pub tags: Tags,
}

/// `at` is a place in it that was found, which the text should show.
pub fn facts(path: &str, at: Option<usize>) -> Option<Facts> {
    if super::asleep(path) {
        return None;
    }
    let m = std::fs::metadata(path).ok()?;
    let secs = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut f = Facts { size: m.len(), modified: secs(m.modified()), created: secs(m.created()), ..Default::default() };
    f.link = std::fs::read_link(path).ok().map(|p| dirs::text(&p));
    if m.is_dir() {
        f.mime = "inode/directory".into();
        f.kind = "Folder".into();
        f.inside = list(path, false);
        f.count = f.inside.len();
        f.inside.truncate(60);
        return Some(f);
    }
    f.mime = mime::of(path).to_string();
    f.kind = mime::describe(&f.mime, path);
    let unknown = f.mime == mime::UNKNOWN;
    if (mime::is_text(&f.mime) || unknown) && !f.mime.contains("svg") && m.is_file() && !os::files::away(&m) {
        let mut b = Vec::new();
        let _ = std::fs::File::open(path).ok()?.take(256 * 1024).read_to_end(&mut b);
        let head = &b[..b.len().min(8192)];
        let text = match std::str::from_utf8(head) {
            Ok(t) => Some(t),
            Err(e) if e.valid_up_to() + 4 > head.len() => std::str::from_utf8(&head[..e.valid_up_to()]).ok(),
            _ => None,
        };
        if let Some(t) = text.filter(|t| !t.contains('\0')) {
            f.text = t.lines().take(60).map(|l| l.replace('\t', "    ")).collect::<Vec<_>>().join("\n");
            if f.size as usize <= b.len() {
                f.lines = b.iter().filter(|c| **c == b'\n').count() + (b.last().is_some_and(|c| *c != b'\n')) as usize;
            }
            if unknown {
                f.mime = "text/plain".into();
                f.kind = "Text".into();
            }
        }
    }
    if tags::may(&text::ending(path).to_lowercase()) && let Some((mut file, m)) = text::open(path) {
        f.tags = tags::read(&mut file, m.len());
    }
    if let Some(t) = at.and_then(|at| text::near(path, at)) {
        f.text = t;
    }
    Some(f)
}
