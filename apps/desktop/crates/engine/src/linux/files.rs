//! Where files are: the user's folders, bookmarks and drives, what was opened
//! lately, and the trash.

use crate::files::{Changed, Item, Mark, Place};
use crate::{dirs, web};
use std::fs::DirEntry;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What the bin is called here.
pub const BIN: &str = "trash";

pub fn drives() -> Vec<Place> {
    let mut out = Vec::new();
    for l in std::fs::read_to_string("/proc/self/mounts").unwrap_or_default().lines() {
        let Some(at) = l.split(' ').nth(1) else { continue };
        if at.starts_with("/run/media/") || at.starts_with("/media/") || at.starts_with("/mnt/") {
            let path = at.replace("\\040", " ");
            out.push(Place { name: path.rsplit('/').next().unwrap_or("Drive").to_string(), path, icon: "drive-harddisk" });
        }
    }
    out
}

/// What is above every folder, where that is not a folder itself.
pub fn top() -> Option<Vec<Item>> {
    None
}

/// The folders to list every file of, the first one last.
pub fn roots() -> Vec<PathBuf> {
    drives().into_iter().map(|d| d.path.into()).chain([dirs::home()]).collect()
}

/// What a folder that is listed is on. Here every one stands for itself.
pub fn drive(root: &str) -> &str {
    root
}

/// Nothing here tells an ordinary program what changed while it did not look.
pub fn mark(_: &str) -> Option<Mark> {
    None
}

pub fn changed(_: &str, _: &mut Mark, _: &mut Changed) -> Option<()> {
    None
}

/// Whether a folder holds only what the system keeps for itself.
pub fn noise(_: &str) -> bool {
    false
}

/// Whether a folder belongs to the system or to programs, not to the user.
pub fn programs(_: &str) -> bool {
    false
}

pub fn places() -> Vec<Place> {
    let home = dirs::home().to_string_lossy().into_owned();
    let mut v = vec![Place { name: "Home".into(), path: home.clone(), icon: "user-home" }];
    let set = std::fs::read_to_string(dirs::config().join("user-dirs.dirs")).unwrap_or_default();
    for (key, name, icon) in [
        ("DESKTOP", "Desktop", "user-desktop"),
        ("DOCUMENTS", "Documents", "folder-documents"),
        ("DOWNLOAD", "Downloads", "folder-download"),
        ("MUSIC", "Music", "folder-music"),
        ("PICTURES", "Pictures", "folder-pictures"),
        ("VIDEOS", "Videos", "folder-videos"),
    ] {
        let path = set
            .lines()
            .find_map(|l| l.strip_prefix(&format!("XDG_{key}_DIR=")))
            .map(|p| p.trim_matches('"').replace("$HOME", &home))
            .unwrap_or_else(|| format!("{home}/{name}"));
        if path.trim_end_matches('/') != home && Path::new(&path).is_dir() {
            v.push(Place { name: name.into(), path, icon });
        }
    }
    // The file manager's own bookmarks.
    let xml = std::fs::read_to_string(dirs::data_home().join("user-places.xbel")).unwrap_or_default();
    for b in xml.split("<bookmark ").skip(1) {
        let (Some(h), Some(t)) = (between(b, "href=\"file://", "\""), between(b, "<title>", "</title>")) else { continue };
        let path = web::decode(&unescape(h));
        if path != "/" && !v.iter().any(|p| p.path.trim_end_matches('/') == path.trim_end_matches('/')) && Path::new(&path).is_dir() {
            v.push(Place { name: unescape(t), path, icon: "folder" });
        }
    }
    v.extend(drives());
    let trash = dirs::data_home().join("Trash/files");
    if trash.is_dir() {
        v.push(Place { name: "Trash".into(), path: trash.to_string_lossy().into_owned(), icon: "user-trash" });
    }
    v.push(Place { name: "Computer".into(), path: "/".into(), icon: "computer" });
    v
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    s.split_once(a)?.1.split_once(b).map(|p| p.0)
}

fn unescape(s: &str) -> String {
    s.replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Files opened lately, newest first, and when.
pub fn recent(limit: usize) -> Vec<(Item, u64)> {
    let xml = std::fs::read_to_string(dirs::data_home().join("recently-used.xbel")).unwrap_or_default();
    let mut v: Vec<(String, String)> = xml
        .split("<bookmark ")
        .skip(1)
        .filter_map(|b| Some((between(b, "modified=\"", "\"")?.to_string(), web::decode(&unescape(between(b, "href=\"file://", "\"")?)))))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<(Item, u64)> = Vec::new();
    for (t, p) in v {
        let hidden = p.contains("/.") || p.starts_with("/tmp/");
        if out.len() < limit && !hidden && !out.iter().any(|i| i.0.path == p) {
            if let Ok(m) = std::fs::metadata(&p) {
                out.push((Item::new(p, m.is_dir()), crate::time::stamp(&t)));
            }
        }
    }
    out
}

/// Move to the trash as the desktop does, so it can be restored.
pub fn trash(path: &str) -> std::io::Result<()> {
    let base = dirs::data_home().join("Trash");
    std::fs::create_dir_all(base.join("files"))?;
    std::fs::create_dir_all(base.join("info"))?;
    let name = Item::new(path.into(), false).name;
    let (stem, ext) = name.rsplit_once('.').filter(|s| !s.0.is_empty()).map_or((name.clone(), String::new()), |(a, b)| (a.into(), format!(".{b}")));
    for n in 0..1000 {
        let to = if n == 0 { name.clone() } else { format!("{stem} {n}{ext}") };
        let info = base.join("info").join(format!("{to}.trashinfo"));
        let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&info) else { continue };
        let when = crate::time::Local::now().iso();
        write!(f, "[Trash Info]\nPath={}\nDeletionDate={when}\n", web::encode_path(path))?;
        let done = std::fs::rename(path, base.join("files").join(&to));
        if done.is_err() {
            let _ = std::fs::remove_file(info);
        }
        return done;
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Empty the trash, by whichever program here can. Whether there is one.
pub fn empty_trash() -> bool {
    let with = [["gio", "trash", "--empty"].as_slice(), &["ktrash6", "--empty"], &["ktrash", "--empty"]].into_iter().find(|l| crate::apps::runs(l[0]));
    with.is_some_and(|l| sys::spawn_detached(std::process::Command::new(l[0]).args(&l[1..])).is_ok())
}

/// A thumbnail another program already made for this file.
pub fn thumbnail(path: &str, _size: u32) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let uri = format!("file://{}", web::encode_path(real.to_str()?));
    let name = crate::md5::hex(uri.as_bytes()) + ".png";
    let base = dirs::cache().parent()?.join("thumbnails");
    ["x-large", "xx-large", "large", "normal"].iter().map(|s| base.join(s).join(&name)).find(|p| p.is_file())
}

/// Whether file managers leave it out.
pub fn hidden(_: &DirEntry, name: &str) -> bool {
    name.starts_with('.')
}
