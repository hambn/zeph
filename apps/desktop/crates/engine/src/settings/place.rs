//! Where the files of the settings are, and those that versions before kept
//! in other places.

use super::{Doc, HEAD, KEYS, MAIN, MAINS, PAST, Settings, group, stem};
use crate::{dirs, folders};
use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The name of the file with the lines, while the folder takes its place.
const ASIDE: &str = "settings-before";

/// Where they are if nobody said otherwise.
pub fn usual() -> PathBuf {
    folders::usual(folders::SETTINGS)
}

/// Whether the environment says where, so that nothing else can.
pub fn settled() -> bool {
    asked().is_some()
}

fn asked() -> Option<PathBuf> {
    absolute(&std::env::var("ZEPH_CONFIG").ok()?)
}

fn absolute(p: &str) -> Option<PathBuf> {
    Some(PathBuf::from(dirs::long(p.trim()))).filter(|p| p.is_absolute())
}

/// Where a version before 0.8 was told to keep them.
fn told() -> Option<PathBuf> {
    absolute(&fs::read_to_string(dirs::before()[0].join("settings-in")).ok()?)
}

pub fn folder() -> PathBuf {
    asked().or_else(told).unwrap_or_else(|| folders::now(folders::SETTINGS))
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
    let ours = |d: &Doc| MAINS.contains(&stem(&d.path)) || KEYS.get().is_none_or(|k| d.all.is_empty() || d.all.iter().any(|m| (k.ours)(group(&m.key))));
    files(dir).into_iter().filter_map(read).filter(ours).collect()
}

impl Settings {
    pub fn load() -> Settings {
        let dir = folder();
        let mut s = Settings { docs: docs(&dir) };
        // Those of before, until `settle` brings them.
        if s.docs.is_empty() && dir == usual() {
            s.docs = docs(&dirs::chosen());
        }
        if s.docs.is_empty() { lines(&dir).map_or(s, |(l, _)| l) } else { s }
    }
}

/// What versions up to 0.7.8 kept, as they wrote it, and in which files.
fn lines(dir: &Path) -> Option<(Settings, Vec<PathBuf>)> {
    let from = [dir.into(), dirs::chosen(), dirs::chosen_before()].into_iter().find(|d: &PathBuf| d.join("settings").is_file() || d.join("library").is_file())?;
    let files: Vec<PathBuf> = ["settings", "library"].map(|n| from.join(n)).into();
    let read = |p: &Path| fs::read_to_string(p).unwrap_or_default();
    let mut s = Settings::read(&read(&files[0]));
    for k in crate::library::read(&read(&files[1])) {
        s.set(&format!("{}{}", crate::library::SAVED, k.word), Some(&k.text));
    }
    Some((s, files))
}

/// Bring what versions before kept elsewhere to where it is now.
pub fn settle() {
    if let Some(p) = told().filter(|_| asked().is_none()) {
        if folders::keep(folders::SETTINGS, &p).is_err() {
            return;
        }
        let _ = fs::remove_file(dirs::before()[0].join("settings-in"));
        // They were in there too.
        let ext = p.join("extensions");
        if ext.is_dir() && ext != folders::usual(folders::EXTENSIONS) && folders::keep(folders::EXTENSIONS, &ext).is_ok() {
            let mut s = Settings::load();
            s.set(folders::EXTENSIONS, Some(&dirs::short(&dirs::text(&ext))));
            let _ = s.save();
        }
    }
    if let Err(e) = settle_in(&folder(), &dirs::chosen()) {
        eprintln!("zeph: could not bring the settings of before: {e}");
    }
    let (ext, new) = (dirs::chosen_before().join("extensions"), folders::now(folders::EXTENSIONS));
    if ext != new && ext.is_dir() && !new.exists() {
        let _ = folders::carry(&ext, &new);
    }
}

fn settle_in(dir: &Path, root: &Path) -> Result<()> {
    let mut brought = false;
    if docs(dir).is_empty() {
        let before = if dir == root.join("settings") { docs(root) } else { Vec::new() };
        if !before.is_empty() {
            brought = true;
            clear(dir)?;
            dirs::private(dir)?;
            for d in &before {
                let name = d.path.file_name().unwrap_or_default().to_string_lossy();
                let name = name.strip_prefix("zeph.").map_or(name.to_string(), |end| format!("settings.{end}"));
                bring(&d.path, &dir.join(name))?;
            }
        } else if let Some((mut s, files)) = lines(dir) {
            if let Some(p) = s.get("update.source").map(String::from) {
                // Only means something on this computer.
                let _ = fs::write(source(), p);
                s.set("update.source", None);
            }
            write_in(&mut s, dir)?;
            for f in files.iter().filter(|f| f.is_file()) {
                fs::remove_file(f)?;
            }
        }
    }
    if !docs(dir).is_empty() {
        let _ = fs::remove_file(dir.with_file_name(ASIDE));
    }
    // What is no setting any more goes, and what Zeph wrote before it said
    // what each is for gets that. Only once: who takes a note out wants it so.
    let mut s = Settings { docs: docs(dir) };
    if s.wrong().is_some() {
        return Ok(());
    }
    PAST.iter().for_each(|k| s.set(k, None));
    for d in s.docs.iter_mut().filter(|d| brought && d.noted() && d.text.starts_with(HEAD)) {
        let keys: Vec<String> = d.all.iter().filter(|m| m.text().is_some()).map(|m| m.key.clone()).collect();
        keys.iter().for_each(|k| d.say(k));
    }
    if s.docs.iter().any(|d| d.changed) { write_in(&mut s, dir) } else { Ok(()) }
}

/// A file may be where the folder should be: the one with the lines.
fn clear(dir: &Path) -> Result<()> {
    if dir.is_file() { fs::rename(dir, dir.with_file_name(ASIDE)) } else { Ok(()) }
}

/// Move one file. A link goes on leading to where it did.
fn bring(from: &Path, to: &Path) -> Result<()> {
    #[cfg(unix)]
    if from.is_symlink() {
        std::os::unix::fs::symlink(from.canonicalize()?, to)?;
        return fs::remove_file(from);
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    dirs::write(to, &fs::read(from)?)?;
    fs::remove_file(from)
}

/// Names the folder this was built from.
pub fn source() -> PathBuf {
    dirs::state().join("source")
}

pub fn write(s: &mut Settings) -> Result<()> {
    write_in(s, &folder())
}

fn write_in(s: &mut Settings, dir: &Path) -> Result<()> {
    if s.docs.iter().any(|d| d.changed && d.path.is_relative()) {
        clear(dir)?;
        fs::create_dir_all(dir)?;
    }
    for d in s.docs.iter_mut().filter(|d| d.changed) {
        d.path = dir.join(&d.path);
        if !MAINS.contains(&stem(&d.path)) && d.is_empty() {
            let _ = fs::remove_file(&d.path);
        } else {
            dirs::write(&d.path, d.text.as_bytes())?;
        }
        d.changed = false;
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

/// Keep the settings in another folder from now on, or with nothing in the
/// usual one. What is there already counts, and else they move.
pub fn move_to(to: &str) -> Result<()> {
    let to = match to.trim() {
        "" => usual(),
        t => match absolute(t) {
            Some(p) if p == usual() => p,
            Some(p) => room(&p),
            None => return Err(Error::other("the whole path is needed, such as ~/dotfiles/zeph")),
        },
    };
    let from = folder();
    if to == from {
        return Ok(());
    }
    if [folders::DATA, folders::MODELS, folders::EXTENSIONS].iter().any(|k| to.starts_with(folders::now(k))) || to == dirs::chosen() {
        return Err(Error::other("that folder of Zeph is for something else"));
    }
    move_in(&from, &to)?;
    folders::keep(folders::SETTINGS, &to)
}

/// A folder full of other things gets one of ours in it.
fn room(to: &Path) -> PathBuf {
    let full = fs::read_dir(to).is_ok_and(|mut d| d.next().is_some());
    if full && docs(to).is_empty() && !to.ends_with("zeph") { to.join("zeph") } else { to.into() }
}

/// Bring the files of one folder to another.
fn move_in(from: &Path, to: &Path) -> Result<()> {
    if to.is_file() {
        return Err(ErrorKind::NotADirectory.into());
    }
    dirs::private(to)?;
    if docs(to).is_empty() {
        for d in docs(from) {
            bring(&d.path, &to.join(d.path.file_name().unwrap_or(MAIN.as_ref())))?;
        }
    }
    // Only if nothing is left in it.
    let _ = fs::remove_dir(from);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(name: &str) -> PathBuf {
        let p = PathBuf::from(dirs::text(&std::env::temp_dir())).join(format!("zeph-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn put(p: PathBuf, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn get(dir: &Path, key: &str) -> Option<String> {
        Settings { docs: docs(dir) }.get(key).map(String::from)
    }

    #[test]
    fn goes_where_it_is_told() {
        let top = top("place");
        let (a, b) = (top.join("a"), top.join("b"));
        put(a.join("settings.jsonc"), "{\n  \"look\": { \"theme\": \"Glass\" }\n}\n");
        // To a folder that is full of other things.
        put(b.join("other"), "x");
        let to = room(&b);
        assert_eq!(to, b.join("zeph"));
        move_in(&a, &to).unwrap();
        assert_eq!(get(&to, "look.theme").as_deref(), Some("Glass"));
        assert!(!a.exists());
        // What is there already counts, and nothing is lost.
        put(a.join("settings.json"), "{\"look\": {\"theme\": \"Midnight\"}}");
        move_in(&to, &a).unwrap();
        assert_eq!(docs(&a).len(), 1);
        assert!(to.join("settings.jsonc").exists());
        let _ = fs::remove_dir_all(&top);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_one() {
        let top = top("link");
        let (root, real) = (top.join("zeph"), top.join("dots/mine"));
        put(real.clone(), "{\n  \"look\": { \"theme\": \"Clear\" }\n}\n");
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink("../dots/mine", root.join("zeph.jsonc")).unwrap();
        let dir = root.join("settings");
        settle_in(&dir, &root).unwrap();
        assert!(dir.join("settings.jsonc").is_symlink() && !root.join("zeph.jsonc").exists());
        let mut s = Settings { docs: docs(&dir) };
        s.set("look.theme", Some("Glass"));
        write_in(&mut s, &dir).unwrap();
        assert!(dir.join("settings.jsonc").is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "{\n  \"look\": { \"theme\": \"Glass\" }\n}\n");
        let _ = fs::remove_dir_all(&top);
    }

    #[test]
    fn brings_the_files_of_before() {
        let top = top("before");
        let (root, dir) = (top.join("zeph"), top.join("zeph/settings"));
        put(root.join("zeph.jsonc"), &format!("{HEAD}{{\n  \"config\": {{\n    \"files\": \"One for each part\"\n  }},\n  \"update\": {{\n    \"auto\": true\n  }}\n}}\n"));
        put(root.join("web.jsonc"), "{\n  // mine\n  \"web\": { \"on\": false }\n}\n");
        put(root.join("places"), "");
        settle_in(&dir, &root).unwrap();
        assert_eq!(files(&dir), [dir.join("settings.jsonc"), dir.join("web.jsonc")]);
        assert_eq!((get(&dir, "config.files"), get(&dir, "update.auto").as_deref(), get(&dir, "web.on").as_deref()), (None, Some("yes"), Some("no")));
        assert_eq!(fs::read_to_string(dir.join("settings.jsonc")).unwrap().replace(HEAD, ""), "{\n  \"update\": {\n    \"auto\": true\n  }\n}\n");
        assert!(files(&root).is_empty());
        // Once done, nothing more changes.
        let s = fs::metadata(dir.join("settings.jsonc")).unwrap().modified().unwrap();
        settle_in(&dir, &root).unwrap();
        assert_eq!(fs::metadata(dir.join("settings.jsonc")).unwrap().modified().unwrap(), s);
        let _ = fs::remove_dir_all(&top);
    }

    #[test]
    fn brings_the_lines_of_before() {
        let top = top("lines");
        let (root, dir) = (top.join("zeph"), top.join("zeph/settings"));
        // The file has the name of the folder.
        put(dir.clone(), "look.theme = Clear\n");
        let mut s = Settings::read(&fs::read_to_string(&dir).unwrap());
        write_in(&mut s, &dir).unwrap();
        assert_eq!(get(&dir, "look.theme").as_deref(), Some("Clear"));
        assert!(root.join(ASIDE).is_file());
        settle_in(&dir, &root).unwrap();
        assert!(!root.join(ASIDE).exists());
        let _ = fs::remove_dir_all(&top);
    }
}
