//! Where the files of the settings are. That itself is kept beside the
//! history, as the files cannot say where they are.

use super::{Doc, KEYS, KIND, FILES, MAIN, Settings, group, stem};
use crate::dirs;
use std::fs;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

fn told() -> PathBuf {
    dirs::state().join("settings-in")
}

/// Where they are if nobody said otherwise.
pub fn usual() -> PathBuf {
    dirs::chosen()
}

/// Whether the environment says where, so that nothing else can.
pub fn settled() -> bool {
    std::env::var_os("ZEPH_CONFIG").is_some_and(|v| !v.is_empty())
}

pub fn folder() -> PathBuf {
    let from = |p: String| Some(PathBuf::from(dirs::long(p.trim()))).filter(|p| p.is_absolute());
    let asked = std::env::var("ZEPH_CONFIG").ok().and_then(from);
    asked.or_else(|| fs::read_to_string(told()).ok().and_then(from)).unwrap_or_else(usual)
}

/// The files in a folder that can hold settings, by name.
fn files(dir: &Path) -> Vec<PathBuf> {
    let ours = |p: &PathBuf| p.extension().is_some_and(|e| e == "json" || e == "jsonc") && !stem(p).starts_with('.');
    let mut v: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(ours).collect();
    v.sort();
    v
}

fn docs(dir: &Path) -> Vec<Doc> {
    let read = |p: PathBuf| Some(Doc::new(&p, fs::read_to_string(&p).ok()?));
    // Other files may be in there too, such as a `package.json`.
    let ours = |d: &Doc| stem(&d.path) == MAIN || KEYS.get().is_none_or(|k| d.all.is_empty() || d.all.iter().any(|m| (k.ours)(group(&m.key))));
    files(dir).into_iter().filter_map(read).filter(ours).collect()
}

impl Settings {
    pub fn load() -> Settings {
        let dir = folder();
        let s = Settings { docs: docs(&dir), gone: Vec::new() };
        if s.docs.is_empty() { take_over(&dir).unwrap_or(s) } else { s }
    }
}

/// What versions up to 0.7.8 kept, as they wrote it.
fn take_over(dir: &Path) -> Option<Settings> {
    let before = dirs::chosen_before();
    let from = [dir, &before].into_iter().find(|d| d.join("settings").is_file() || d.join("library").is_file())?;
    let read = |name: &str| fs::read_to_string(from.join(name)).unwrap_or_default();
    let mut s = Settings::read(&read("settings"));
    for k in crate::library::read(&read("library")) {
        s.set(&format!("{}{}", crate::library::SAVED, k.word), Some(&k.text));
    }
    if let Some(p) = s.get("update.source").map(String::from) {
        // Only means something on this computer.
        let _ = fs::write(source(), p);
        s.set("update.source", None);
    }
    if from != dir && !dir.join("extensions").exists() && fs::create_dir_all(dir).is_ok() {
        let _ = fs::rename(from.join("extensions"), dir.join("extensions"));
    }
    if s.save().is_ok() {
        for name in ["settings", "library"] {
            let _ = fs::remove_file(from.join(name));
        }
    }
    Some(s)
}

/// Names the folder this was built from.
pub fn source() -> PathBuf {
    dirs::state().join("source")
}

pub fn write(s: &mut Settings) -> Result<()> {
    write_in(s, &folder())
}

fn write_in(s: &mut Settings, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    for d in s.docs.iter_mut().filter(|d| d.changed) {
        d.path = dir.join(&d.path);
        if stem(&d.path) != MAIN && d.is_empty() {
            let _ = fs::remove_file(&d.path);
        } else {
            dirs::write(&d.path, d.text.as_bytes())?;
        }
        d.changed = false;
    }
    for p in s.gone.drain(..) {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

/// Tells one state of the files from another, to notice changes made elsewhere.
pub fn stamp() -> u64 {
    let mut n = 0xcbf2_9ce4_8422_2325_u64;
    for p in files(&folder()) {
        let m = fs::metadata(&p).ok();
        let when = m.as_ref().and_then(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        for b in p.to_string_lossy().bytes().chain(when.to_le_bytes()).chain(m.map_or(0, |m| m.len()).to_le_bytes()) {
            n = (n ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    n
}

/// Keep the settings and extensions in another folder from now on, or with
/// nothing in the usual one. What is there already counts, and else they move.
pub fn move_to(to: &str) -> Result<()> {
    let from = folder();
    let to = match to.trim() {
        "" => usual(),
        t => PathBuf::from(dirs::long(t)),
    };
    if !to.is_absolute() {
        return Err(Error::other("the whole path is needed, such as ~/dotfiles/zeph"));
    }
    let to = if to == usual() { to } else { room(&to) };
    if to == from {
        return Ok(());
    }
    bring(&from, &to)?;
    if to == usual() {
        let _ = fs::remove_file(told());
        return Ok(());
    }
    dirs::write(&told(), dirs::text(&to).as_bytes())
}

/// A folder full of other things gets one of ours in it.
fn room(to: &Path) -> PathBuf {
    let full = fs::read_dir(to).is_ok_and(|mut d| d.next().is_some());
    if full && docs(to).is_empty() && !to.ends_with("zeph") { to.join("zeph") } else { to.into() }
}

/// Bring the files and the extensions of one folder to another.
fn bring(from: &Path, to: &Path) -> Result<()> {
    let (ext, new) = (from.join("extensions"), to.join("extensions"));
    if to.starts_with(&ext) {
        return Err(Error::other("that is a folder of extensions"));
    }
    dirs::private(to)?;
    let mut moved = Vec::new();
    if docs(to).is_empty() {
        for d in docs(from) {
            let new = to.join(d.path.file_name().unwrap_or_default());
            dirs::write(&new, d.text.as_bytes())?;
            moved.push(d.path);
        }
    }
    if ext.is_dir() && !new.exists() {
        carry(&ext, &new)?;
    }
    for p in moved {
        let _ = fs::remove_file(p);
    }
    // Only if nothing is left in it.
    let _ = fs::remove_dir(from);
    Ok(())
}

/// Move a folder, to another drive as well.
fn carry(from: &Path, to: &Path) -> Result<()> {
    fn copy(from: &Path, to: &Path) -> Result<()> {
        if !from.is_dir() {
            return fs::copy(from, to).map(|_| ());
        }
        fs::create_dir_all(to)?;
        fs::read_dir(from)?.try_for_each(|e| e.and_then(|e| copy(&e.path(), &to.join(e.file_name()))))
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy(from, to)?;
    fs::remove_dir_all(from)
}

/// Whether a key says how the files are arranged.
pub fn arranges(key: &str) -> bool {
    key == FILES || key == KIND
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that depends on where the home is, in one test, as that is one for
    /// the whole program.
    #[test]
    #[cfg(unix)]
    fn goes_where_it_is_told() {
        let top = std::env::temp_dir().join(format!("zeph-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        let (a, b, real) = (top.join("a"), top.join("b"), top.join("real"));
        for d in [&a, &b, &real] {
            fs::create_dir_all(d).unwrap();
        }
        let put = |p: PathBuf, t: &str| fs::write(p, t).unwrap();
        // A link stays one, and what it leads to is written.
        put(real.join("mine"), "{\n  \"look\": { \"theme\": \"Clear\" }\n}\n");
        std::os::unix::fs::symlink(real.join("mine"), a.join("zeph.jsonc")).unwrap();
        let mut s = Settings { docs: docs(&a), gone: Vec::new() };
        s.set("look.theme", Some("Glass"));
        write_in(&mut s, &a).unwrap();
        assert!(a.join("zeph.jsonc").is_symlink());
        assert_eq!(fs::read_to_string(real.join("mine")).unwrap(), "{\n  \"look\": { \"theme\": \"Glass\" }\n}\n");
        // To a folder that is full of other things, with the extensions.
        fs::create_dir_all(a.join("extensions/one")).unwrap();
        put(a.join("extensions/one/run"), "x");
        put(b.join("other"), "x");
        let to = room(&b);
        assert_eq!(to, b.join("zeph"));
        bring(&a, &to).unwrap();
        assert_eq!(Settings { docs: docs(&to), gone: Vec::new() }.get("look.theme"), Some("Glass"));
        assert!(to.join("extensions/one/run").is_file() && !a.exists());
        // What is there already counts, and nothing is lost.
        fs::create_dir_all(&a).unwrap();
        put(a.join("zeph.json"), "{\"look\": {\"theme\": \"Midnight\"}}");
        bring(&to, &a).unwrap();
        assert_eq!(docs(&a).len(), 1);
        assert!(to.join("zeph.jsonc").exists() && a.join("extensions/one/run").is_file());
        assert!(bring(&a, &a.join("extensions/two")).is_err());
        let _ = fs::remove_dir_all(&top);
    }
}
