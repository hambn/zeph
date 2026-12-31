//! The folders of Zeph, each for one kind of thing: the settings, what it
//! keeps for itself, the models and the extensions. All are in one folder
//! until the user wants one of them elsewhere.
//!
//! Where one should be is a setting. Where it is now is in a small file
//! beside them, `places`, so that a setting changed by hand moves the folder
//! too, and the settings themselves can be found.

use crate::dirs;
use crate::settings::{self, Settings};
use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "folders.settings";
/// History, what was learned, and lists for searching.
pub const DATA: &str = "folders.data";
/// What was downloaded to read pictures and the like: a folder for each kind.
pub const MODELS: &str = "folders.models";
pub const OCR: &str = "folders.ocr";
pub const EXTENSIONS: &str = "folders.extensions";
/// Those that are a setting. One comes after the one it is in.
pub const ALL: &[&str] = &[DATA, MODELS, OCR, EXTENSIONS];

/// In the folders that Zeph fills by itself. It keeps them out of a
/// repository, and tells them from folders that happen to have the same name.
const MARK: &str = ".gitignore";
const MARKED: &str = "# Zeph keeps this folder by itself. Nothing in it is for a repository.\n*\n";

/// The one they are all in.
struct Home(PathBuf);

/// Where one of them is now.
pub fn now(key: &str) -> PathBuf {
    Home(dirs::chosen()).now(key)
}

/// Where it is if nobody said otherwise.
pub fn usual(key: &str) -> PathBuf {
    Home(dirs::chosen()).usual(key)
}

/// The same, there and with its mark.
pub fn made(key: &str) -> PathBuf {
    let p = now(key);
    mark(&p);
    p
}

/// Have each folder be where the settings want it.
pub fn follow(s: &Settings) -> Result<()> {
    Home(dirs::chosen()).follow(s)
}

/// The path that a folder gets when this is asked for, or why it can't.
pub fn fit(key: &str, asked: &str) -> Result<PathBuf> {
    Home(dirs::chosen()).fit(key, asked)
}

/// Move one of them to where this asks for, and say what its setting is then.
/// Only for when no launcher runs that may be writing in it.
pub fn move_to(key: &str, asked: &str) -> Result<Option<String>> {
    let home = Home(dirs::chosen());
    let to = home.fit(key, asked)?;
    home.bring(key, &to)?;
    Ok((to != home.usual(key)).then(|| said(&to)))
}

/// Take away everything that Zeph kept. What the user may have written goes to
/// the trash; in a folder of their own it stays.
pub fn erase() -> Result<()> {
    settle();
    Home(dirs::chosen()).erase(|p| crate::files::trash(&dirs::text(p)))
}

/// Keep where the settings are, which is the only one they can't say.
pub fn keep(key: &str, at: &Path) -> Result<()> {
    Home(dirs::chosen()).keep(key, at)
}

/// Whether Zeph made this folder for itself.
pub fn is_marked(p: &Path) -> bool {
    fs::read_to_string(p.join(MARK)).is_ok_and(|t| t == MARKED)
}

fn mark(p: &Path) {
    if !p.join(MARK).exists() && dirs::private(p).is_ok() {
        let _ = fs::write(p.join(MARK), MARKED);
    }
}

fn is_full(p: &Path) -> bool {
    fs::read_dir(p).is_ok_and(|mut d| d.any(|e| e.is_ok_and(|e| e.file_name() != MARK)))
}

/// As it is written down: the same for whoever has it on more than one computer.
fn said(p: &Path) -> String {
    p.strip_prefix(dirs::home()).map_or_else(|_| dirs::text(p), |r| format!("~/{}", dirs::text(r)))
}

/// Delete a folder. Who was asked to end may hold a file in it for a moment.
fn delete(p: &Path) -> Result<()> {
    for n in 0.. {
        match fs::remove_dir_all(p) {
            Err(e) if e.kind() != ErrorKind::NotFound && n >= 20 => return Err(Error::other(format!("{}: {e}", p.display()))),
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => break,
        }
    }
    Ok(())
}

/// The last part of the usual path.
fn leaf(key: &str) -> &str {
    key.rsplit('.').next().unwrap_or(key)
}

impl Home {
    fn places(&self) -> PathBuf {
        self.0.join("places")
    }

    fn kept(&self) -> Vec<(String, PathBuf)> {
        let t = fs::read_to_string(self.places()).unwrap_or_default();
        t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (format!("folders.{}", k.trim()), PathBuf::from(dirs::long(v.trim())))).filter(|(_, p)| p.is_absolute()).collect()
    }

    fn usual(&self, key: &str) -> PathBuf {
        if key == OCR { self.now(MODELS).join("ocr") } else { self.0.join(leaf(key)) }
    }

    fn now(&self, key: &str) -> PathBuf {
        self.kept().into_iter().find(|(k, _)| k == key).map_or_else(|| self.usual(key), |(_, p)| p)
    }

    fn keep(&self, key: &str, at: &Path) -> Result<()> {
        let mut v = self.kept();
        v.retain(|(k, _)| k != key);
        if at != self.usual(key) {
            v.push((key.into(), at.into()));
        }
        self.write(&v)
    }

    fn write(&self, v: &[(String, PathBuf)]) -> Result<()> {
        if v.is_empty() {
            let _ = fs::remove_file(self.places());
            return Ok(());
        }
        dirs::private(&self.0)?;
        let head = "# Where these folders of Zeph are now. Their settings say where they should be.\n";
        let lines = v.iter().map(|(k, p)| format!("{} = {}\n", leaf(k), said(p)));
        dirs::write(&self.places(), std::iter::once(head.to_string()).chain(lines).collect::<String>().as_bytes())
    }

    fn fit(&self, key: &str, asked: &str) -> Result<PathBuf> {
        if asked.trim().is_empty() {
            return Ok(self.usual(key));
        }
        let to = PathBuf::from(dirs::long(asked.trim()));
        if !to.is_absolute() {
            return Err(Error::other("the whole path is needed, such as ~/zeph"));
        }
        if to.exists() && !to.is_dir() {
            return Err(Error::other("that is a file"));
        }
        let now = self.now(key);
        if to == now || to == self.usual(key) {
            return Ok(to);
        }
        // A folder full of other things gets one of ours in it.
        let taken = is_marked(&to) || key == EXTENSIONS && crate::extend::any_in(&to);
        let to = match is_full(&to) && !taken {
            true if to.ends_with("zeph") => to.join(leaf(key)),
            true => to.join(format!("zeph-{}", leaf(key))),
            false => to,
        };
        if to != now && to.starts_with(&now) {
            return Err(Error::other("that is inside the folder itself"));
        }
        let others = [SETTINGS, DATA, MODELS, OCR, EXTENSIONS].into_iter().filter(|k| *k != key).map(|k| self.now(k));
        if to == self.0 || others.into_iter().any(|o| o == to) || key != DATA && to.starts_with(self.now(DATA)) {
            return Err(Error::other("that folder of Zeph is for something else"));
        }
        Ok(to)
    }

    fn follow(&self, s: &Settings) -> Result<()> {
        let mut done = Ok(());
        for key in ALL {
            let r = self.fit(key, s.get(key).unwrap_or("")).and_then(|to| self.bring(key, &to));
            done = done.and(r.map_err(|e| Error::other(format!("{}: {e}", leaf(key)))));
        }
        done
    }

    fn erase(&self, trash: impl Fn(&Path) -> Result<()>) -> Result<()> {
        // The inner one first: it may be somewhere else.
        for key in [OCR, MODELS, DATA] {
            let p = self.now(key);
            if is_marked(&p) || p.starts_with(&self.0) {
                delete(&p)?;
            }
        }
        // Not one that was only named for all of this.
        let ours = self.0.file_name().is_some_and(|n| n.eq_ignore_ascii_case("zeph"));
        if !ours || !self.0.is_dir() {
            return Ok(());
        }
        let _ = fs::remove_file(self.places());
        for key in [SETTINGS, EXTENSIONS] {
            let _ = fs::remove_dir(self.usual(key));
        }
        if fs::remove_dir(&self.0).is_ok() { Ok(()) } else { trash(&self.0) }
    }

    /// Move one of them. What is there already counts, and else all goes along.
    fn bring(&self, key: &str, to: &Path) -> Result<()> {
        let from = self.now(key);
        if from == to {
            return Ok(());
        }
        if from.is_dir() && !is_full(to) {
            carry(&from, to)?;
        }
        // What was in it went along.
        let mut v = self.kept();
        for (_, p) in v.iter_mut().filter(|(k, _)| k != key) {
            if let Ok(rest) = p.strip_prefix(&from) {
                *p = to.join(rest);
            }
        }
        self.write(&v)?;
        self.keep(key, to)
    }
}

/// Move a folder, to another drive as well, onto nothing or an empty one.
pub(crate) fn carry(from: &Path, to: &Path) -> Result<()> {
    fn copy(from: &Path, to: &Path) -> Result<()> {
        if from.is_symlink() || !from.is_dir() {
            return fs::copy(from, to).map(|_| ());
        }
        dirs::private(to)?;
        fs::read_dir(from)?.try_for_each(|e| e.and_then(|e| copy(&e.path(), &to.join(e.file_name()))))
    }
    dirs::private(to.parent().unwrap_or(to))?;
    if to.is_dir() && !is_full(to) {
        let _ = fs::remove_file(to.join(MARK));
        let _ = fs::remove_dir(to);
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(e) = copy(from, to) {
        // Half of it is worse than none.
        let _ = fs::remove_dir_all(to);
        return Err(e);
    }
    fs::remove_dir_all(from)
}

/// Take over what versions up to 0.7.8 kept in other places. Only for when
/// no launcher of such a version runs, as it would find nothing any more.
pub fn settle() {
    settings::settle();
    let [state, cache] = dirs::before();
    if state.is_dir() {
        let _ = fs::remove_file(state.join("settings-in"));
        join(&state, &dirs::state());
    }
    if cache.is_dir() {
        join(&cache, &dirs::cache());
        // It can all be made again.
        let _ = fs::remove_dir_all(&cache);
    }
}

/// Bring what is in a folder into another. Of two alike the newer one stays.
fn join(from: &Path, to: &Path) {
    let when = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    for e in fs::read_dir(from).into_iter().flatten().flatten() {
        let (old, new) = (e.path(), to.join(e.file_name()));
        if old.is_dir() && new.is_dir() {
            join(&old, &new);
        } else if !new.exists() || when(&old) > when(&new) {
            if let Err(e) = if old.is_dir() { carry(&old, &new) } else { fs::rename(&old, &new).or_else(|_| fs::copy(&old, &new).map(|_| ())) } {
                eprintln!("zeph: could not move {}: {e}", old.display());
                continue;
            }
        }
        let _ = fs::remove_file(&old);
    }
    let _ = fs::remove_dir(from);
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

    fn put(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn set(v: &[(&str, &Path)]) -> Settings {
        let mut s = Settings::default();
        v.iter().for_each(|(k, p)| s.set(k, Some(&dirs::text(p))));
        s
    }

    #[test]
    fn each_goes_where_it_is_wanted() {
        let t = top("folders");
        let h = Home(t.join("zeph"));
        for k in [DATA, MODELS] {
            mark(&h.now(k));
        }
        put(&h.now(DATA).join("clips/1"), "a");
        put(&h.now(OCR).join("quick/read"), "b");
        h.follow(&Settings::default()).unwrap();
        assert!(!h.places().exists());
        // Models with all kinds in them, and then one kind elsewhere.
        h.follow(&set(&[(DATA, &t.join("d")), (MODELS, &t.join("m"))])).unwrap();
        assert!(t.join("d/clips/1").is_file() && t.join("m/ocr/quick/read").is_file());
        assert!(!h.0.join("data").exists() && !h.0.join("models").exists() && is_marked(&t.join("m")));
        assert_eq!(h.now(OCR), t.join("m/ocr"));
        h.follow(&set(&[(DATA, &t.join("d")), (MODELS, &t.join("m")), (OCR, &t.join("o"))])).unwrap();
        assert!(t.join("o/quick/read").is_file() && !t.join("m/ocr").exists());
        // Back to how it was.
        h.follow(&Settings::default()).unwrap();
        assert!(h.0.join("data/clips/1").is_file() && h.0.join("models/ocr/quick/read").is_file() && !h.places().exists());
        fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn takes_no_folder_of_others() {
        let t = top("others");
        let h = Home(t.join("zeph"));
        put(&h.now(DATA).join("clips/1"), "a");
        put(&t.join("full/photo"), "x");
        h.follow(&set(&[(DATA, &t.join("full"))])).unwrap();
        assert_eq!(h.now(DATA), t.join("full/zeph-data"));
        assert!(t.join("full/zeph-data/clips/1").is_file() && t.join("full/photo").is_file());
        // The same wish says the same the next time.
        h.follow(&set(&[(DATA, &t.join("full"))])).unwrap();
        assert_eq!(h.now(DATA), t.join("full/zeph-data"));
        let not = |k, p: PathBuf| assert!(h.fit(k, &dirs::text(&p)).is_err(), "{k} {}", p.display());
        not(DATA, h.now(DATA).join("in"));
        not(MODELS, h.now(DATA).join("in"));
        not(MODELS, h.now(EXTENSIONS));
        not(MODELS, t.join("full/photo"));
        not(EXTENSIONS, h.now(SETTINGS));
        assert!(h.fit(MODELS, "some/where").is_err());
        fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn what_is_there_already_counts() {
        let t = top("there");
        let h = Home(t.join("zeph"));
        put(&h.now(MODELS).join("ocr/a"), "old");
        mark(&t.join("m"));
        put(&t.join("m/ocr/b"), "new");
        h.follow(&set(&[(MODELS, &t.join("m"))])).unwrap();
        assert!(t.join("m/ocr/b").is_file() && !t.join("m/ocr/a").exists() && h.0.join("models/ocr/a").is_file());
        // Extensions have no mark, but are known by what they are.
        put(&h.now(EXTENSIONS).join("one/extension"), "keyword = a\nrun = b\n");
        put(&t.join("dots/two/extension"), "keyword = c\nrun = d\n");
        assert_eq!(h.fit(EXTENSIONS, &dirs::text(&t.join("dots"))).unwrap(), t.join("dots"));
        fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn nothing_is_left() {
        let t = top("erase");
        let h = Home(t.join("zeph"));
        put(&h.now(SETTINGS).join("settings.jsonc"), "{}");
        for k in [DATA, MODELS] {
            mark(&h.now(k));
        }
        put(&h.now(DATA).join("clips/1"), "a");
        h.follow(&set(&[(MODELS, &t.join("m"))])).unwrap();
        put(&t.join("m/ocr/quick/read"), "b");
        let bin = t.join("bin");
        h.erase(|p| fs::rename(p, &bin)).unwrap();
        assert!(!h.0.exists() && !t.join("m").exists());
        assert!(bin.join("settings/settings.jsonc").is_file() && !bin.join("data").exists() && !bin.join("places").exists());
        // With nothing that someone wrote, nothing goes to the trash.
        mark(&h.now(DATA));
        h.erase(|_| panic!("the trash")).unwrap();
        assert!(!h.0.exists());
        fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn joins_what_was_apart() {
        let t = top("join");
        for (p, x) in [("a/usage", "1"), ("a/clips/1", "1"), ("a/clips/2", "1"), ("b/clips/2", "2")] {
            put(&t.join(p), x);
        }
        let old = std::time::SystemTime::UNIX_EPOCH;
        fs::File::options().write(true).open(t.join("a/clips/2")).unwrap().set_modified(old).unwrap();
        join(&t.join("a"), &t.join("b"));
        let read = |p: &str| fs::read_to_string(t.join(p)).unwrap();
        assert_eq!([read("b/usage"), read("b/clips/1"), read("b/clips/2")], ["1", "1", "2"]);
        assert!(!t.join("a").exists());
        fs::remove_dir_all(t).unwrap();
    }
}
