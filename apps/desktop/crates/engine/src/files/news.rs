//! What changed since every file was listed.
//!
//! Some systems write down for each drive in which folders names came and went.
//! Reading that takes a moment, so nothing has to watch: when somebody looks,
//! only those folders are read again. They go into a second, small list, which
//! counts more than the first one.

use super::index::{self, Walk, parts, put};
use super::{same, within};
use crate::{dirs, os};
use std::collections::{BTreeMap, HashSet};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A small list that has grown larger than this becomes part of the first one.
const SMALL: usize = 512 * 1024;
/// Even a list that is kept up to date is made anew after so long.
const WEEK: u64 = 7 * 86400;

/// Folders in which something came or went, and folders that are new where
/// they are now.
#[derive(Default)]
pub struct Changed {
    pub folders: HashSet<String>,
    pub new: HashSet<String>,
}

/// How far a drive's own notes were read: which notes, and up to where.
pub type Mark = (u64, i64);

/// When every file was listed, and each drive's mark, if it keeps notes.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    listed: u64,
    drives: Vec<(String, Option<Mark>)>,
}

/// Held by whoever changes the lists.
pub static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn path(base: &Path) -> PathBuf {
    base.join("files-new")
}

impl State {
    pub fn now(roots: &[String]) -> State {
        let mut drives: Vec<(String, Option<Mark>)> = Vec::new();
        for d in roots.iter().map(|r| os::files::drive(r)) {
            if !drives.iter().any(|x| x.0 == d) {
                drives.push((d.to_string(), os::files::mark(d)));
            }
        }
        State { listed: crate::time::now(), drives }
    }

    pub fn read(base: &Path) -> Option<State> {
        let text = std::fs::read_to_string(base.join("files-at")).ok()?;
        let mut lines = text.lines();
        let listed = lines.next()?.parse().ok()?;
        let drive = |l: &str| {
            let mut p = l.splitn(3, ' ');
            let (id, at) = (p.next()?.parse().ok(), p.next()?.parse().ok());
            Some((p.next()?.to_string(), id.zip(at)))
        };
        Some(State { listed, drives: lines.map(drive).collect::<Option<_>>()? })
    }

    pub fn write(&self, base: &Path) -> io::Result<()> {
        let mut s = format!("{}\n", self.listed);
        for (d, mark) in &self.drives {
            s += &mark.map_or(format!("- - {d}\n"), |(id, at)| format!("{id} {at} {d}\n"));
        }
        dirs::write(&base.join("files-at"), s.as_bytes())
    }
}

/// Look at the state, unless the lists are being changed right now.
fn with<T>(f: impl FnOnce(&Option<State>) -> T) -> Option<T> {
    let mut s = STATE.try_lock().ok()?;
    if s.is_none() {
        *s = State::read(&dirs::cache()).filter(|_| index::path(&dirs::cache()).is_file());
    }
    Some(f(&s))
}

/// Whether every file has to be listed again. Drives that keep notes don't
/// need that `after` some time.
pub fn stale(after: Duration) -> bool {
    let old = |s: &State| {
        let age = crate::time::now().checked_sub(s.listed).unwrap_or(u64::MAX);
        age > if s.drives.iter().all(|d| d.1.is_some()) { WEEK } else { after.as_secs() }
    };
    with(|s| s.as_ref().is_none_or(old)).unwrap_or(false)
}

/// Whether it is worth asking for changes: there are notes, and the last look
/// was not just now.
pub fn due() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if !with(|s| s.as_ref().is_some_and(|s| s.drives.iter().any(|d| d.1.is_some()))).unwrap_or(false) {
        return false;
    }
    let mut last = LAST.lock().unwrap();
    let due = last.is_none_or(|t| t.elapsed() > Duration::from_secs(2));
    if due {
        *last = Some(Instant::now());
    }
    due
}

/// Put what changed into the list for `find`. True when it is now another one.
/// An error means that every file has to be listed again.
pub fn catch_up() -> io::Result<bool> {
    // Somebody else is at it.
    let Ok(mut held) = STATE.try_lock() else { return Ok(false) };
    let base = dirs::cache();
    let mut state = held.take().or_else(|| State::read(&base)).ok_or(ErrorKind::NotFound)?;
    let new = follow(&base, os::files::roots().iter().map(|r| dirs::text(r)).collect(), &mut state)?;
    *held = Some(state);
    Ok(new)
}

fn follow(base: &Path, roots: Vec<String>, state: &mut State) -> io::Result<bool> {
    if roots.iter().any(|r| !state.drives.iter().any(|d| d.0 == os::files::drive(r))) {
        return Err(ErrorKind::NotFound.into()); // a new drive
    }
    let mut changed = Changed::default();
    for (d, mark) in &mut state.drives {
        // One that was taken out is asked again when it is back.
        if let Some(m) = mark.as_mut().filter(|_| roots.iter().any(|r| os::files::drive(r) == *d)) {
            os::files::changed(d, m, &mut changed).ok_or(ErrorKind::NotFound)?;
        }
    }
    let new = apply(base, Walk::new(roots), &changed)?;
    // Not every little step is worth a write: reading some notes twice is quick.
    let far = |a: &Option<Mark>, b: &Option<Mark>| a.zip(*b).is_some_and(|(a, b)| b.1 - a.1 > 4 << 20);
    if new || State::read(base).is_none_or(|old| old.drives.iter().zip(&state.drives).any(|(a, b)| far(&a.1, &b.1))) {
        state.write(base)?;
    }
    Ok(new)
}

/// The small list, taken apart: what is gone, and the names in each folder.
#[derive(Default)]
struct News {
    gone: HashSet<String>,
    folders: BTreeMap<String, String>,
}

/// Which folders of the first list no longer count.
pub struct Skips<'a> {
    gone: HashSet<&'a str>,
    told: HashSet<&'a str>,
    top: Option<&'a str>,
}

impl<'a> Skips<'a> {
    /// By what is in the small list.
    pub fn new(news: &'a [u8]) -> Skips<'a> {
        let mut s = Skips { gone: HashSet::new(), told: HashSet::new(), top: None };
        for p in parts(news) {
            if p.gone { &mut s.gone } else { &mut s.told }.insert(p.dir);
        }
        s
    }

    /// Asked for one folder after the other, as they are in the list: what is
    /// in a folder comes right after it.
    pub fn has(&mut self, dir: &'a str) -> bool {
        if self.gone.is_empty() && self.told.is_empty() {
            return false;
        }
        if self.top.is_some_and(|t| within(dir, t)) {
            return true;
        }
        self.top = self.gone.contains(dir).then_some(dir);
        self.top.is_some() || self.told.contains(dir)
    }
}

/// Read the folders that changed again, and those that are new.
fn apply(base: &Path, mut walk: Walk, changed: &Changed) -> io::Result<bool> {
    if changed.folders.is_empty() {
        return Ok(false);
    }
    let main = sys::Map::file(&index::path(base))?;
    let old = std::fs::read(path(base)).unwrap_or_default();
    // Of the folders that changed, those in the list that hold something else now.
    let mut again: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut lost: Vec<String> = Vec::new();
    let mut skips = Skips::new(&old);
    let main_parts = parts(&main).filter(|p| !skips.has(p.dir));
    for p in main_parts.chain(parts(&old).filter(|p| !p.gone)).filter(|p| changed.folders.contains(p.dir)) {
        match walk.read(p.dir) {
            Some((names, inner)) if names.as_bytes() != p.names || inner.iter().any(|i| changed.new.contains(i)) => {
                again.insert(p.dir.into(), (names, inner));
            }
            Some(_) => {}
            None => lost.push(p.dir.into()),
        }
    }
    // A place to begin at that was not there before.
    let begun: Vec<String> = walk.roots.iter().filter(|r| changed.new.iter().any(|n| same(n, r))).cloned().collect();
    if again.is_empty() && lost.is_empty() && begun.is_empty() {
        return Ok(false);
    }
    // In them, which folders are known, and which are no longer there.
    let inner: HashSet<&str> = again.values().flat_map(|a| a.1.iter().map(String::as_str)).collect();
    let mut known: HashSet<&str> = HashSet::new();
    let mut skips = Skips::new(&old);
    let main_parts = parts(&main).filter(|p| !skips.has(p.dir));
    for p in main_parts.chain(parts(&old).filter(|p| !p.gone)) {
        if inner.contains(p.dir) {
            known.insert(p.dir);
        } else if p.dir.rsplit_once('/').is_some_and(|(up, _)| again.contains_key(up) || again.contains_key(&p.dir[..=up.len()])) && !walk.is_root(p.dir) {
            lost.push(p.dir.into());
        }
    }
    let todo: Vec<String> = inner.iter().filter(|i| !known.contains(*i) || changed.new.contains(**i)).map(|i| i.to_string()).collect();
    lost.extend(todo.iter().filter(|t| known.contains(t.as_str())).chain(&begun).cloned());

    let mut news = News::default();
    for p in parts(&old) {
        if p.gone {
            news.gone.insert(p.dir.into());
        } else if !lost.iter().any(|l| within(p.dir, l)) {
            news.folders.insert(p.dir.into(), String::from_utf8_lossy(p.names).into_owned());
        }
    }
    news.gone.extend(lost);
    news.folders.extend(again.into_iter().map(|(d, a)| (d, a.0)));
    walk.all([todo, begun].concat(), |d, names| {
        news.folders.insert(d.into(), names.into());
        Ok(())
    })?;
    write(base, &main, &news)?;
    Ok(true)
}

fn write(base: &Path, main: &[u8], news: &News) -> io::Result<()> {
    let mut small = Vec::new();
    for g in &news.gone {
        put(&mut small, g, true, b"")?;
    }
    for (d, names) in &news.folders {
        put(&mut small, d, false, names.as_bytes())?;
    }
    if small.len() <= SMALL {
        return dirs::write(&path(base), &small);
    }
    // Both lists in one.
    let tmp = index::path(base).with_extension(format!("part{}", std::process::id()));
    let mut out = io::BufWriter::new(std::fs::File::create(&tmp)?);
    let mut skips = Skips::new(&small);
    let mut new: Vec<_> = parts(&small).filter(|p| !p.gone).collect();
    // What is in a folder has to come right after it.
    new.sort_by(|a, b| a.dir.split('/').cmp(b.dir.split('/')));
    for p in parts(main).filter(|p| !skips.has(p.dir)).chain(new) {
        put(&mut out, p.dir, false, p.names)?;
    }
    out.flush()?;
    drop(out);
    std::fs::rename(tmp, index::path(base))?;
    // There is none yet when this much changed at once.
    let _ = std::fs::remove_file(path(base));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::find::{Want, find_in};
    use std::fs;
    use std::sync::atomic::AtomicU64;

    /// A home folder to change, and a place for its lists.
    struct Home(PathBuf, String);
    impl Home {
        fn new(name: &str) -> Home {
            let top = std::env::temp_dir().join(format!("zeph-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&top);
            fs::create_dir_all(top.join("lists")).unwrap();
            fs::create_dir_all(top.join("home")).unwrap();
            // Without the short names of old that %TEMP% may have.
            let home = dirs::text(&fs::canonicalize(top.join("home")).unwrap());
            Home(top.join("lists"), home.trim_start_matches("//?/").into())
        }

        fn at(&self, p: &str) -> String {
            format!("{}/{p}", self.1)
        }

        fn file(&self, p: &str) {
            fs::create_dir_all(dirs::above(&self.at(p))).unwrap();
            fs::write(self.at(p), "").unwrap();
        }

        fn list(&self) -> State {
            index::write(&self.0, vec![self.1.clone()]).unwrap().0
        }

        fn walk(&self) -> Walk {
            Walk::new(vec![self.1.clone()])
        }

        fn changed(&self, folders: &[&str], new: &[&str]) -> bool {
            let all = |v: &[&str]| v.iter().map(|p| self.at(p).trim_end_matches('/').to_string()).collect();
            apply(&self.0, self.walk(), &Changed { folders: all(folders), new: all(new) }).unwrap()
        }

        /// Everything that is listed for a word, whether or not it is there.
        fn listed(&self, word: &str) -> Vec<String> {
            let (main, small) = (fs::read(index::path(&self.0)).unwrap(), fs::read(path(&self.0)).unwrap_or_default());
            let mut skips = Skips::new(&small);
            let all = parts(&small).filter(|p| !p.gone).chain(parts(&main).filter(|p| !skips.has(p.dir)));
            let mut v: Vec<String> = all.flat_map(|p| String::from_utf8_lossy(p.names).lines().map(|l| format!("{}/{}", p.dir, &l[2..])).collect::<Vec<_>>()).filter(|p| dirs::name(p).contains(word)).map(|p| p[self.1.len() + 1..].to_string()).collect();
            v.sort();
            v
        }

        fn find(&self, q: &str, want: Want) -> Vec<String> {
            find_in(&self.0, q, &want, 60, &AtomicU64::new(1), 1).into_iter().map(|i| i.path[self.1.len() + 1..].to_string()).collect()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    #[test]
    fn what_changed_is_found() {
        let h = Home::new("news");
        ["Docs/kite one.txt", "Docs/Old/deep/kite two.txt", "Docs/Old b/kite three.txt", "Pics/kite.png"].iter().for_each(|f| h.file(f));
        let state = h.list();
        assert_eq!(h.listed("kite"), ["Docs/Old b/kite three.txt", "Docs/Old/deep/kite two.txt", "Docs/kite one.txt", "Pics/kite.png"]);
        assert!(!h.changed(&["Docs", "Pics", "Elsewhere"], &[]), "nothing is different");

        // A new file, one less, and a folder with everything in it renamed.
        h.file("Pics/kite new.png");
        fs::remove_file(h.at("Docs/kite one.txt")).unwrap();
        fs::rename(h.at("Docs/Old"), h.at("Docs/New")).unwrap();
        assert!(h.changed(&["Docs", "Pics"], &["Docs/New"]));
        state.write(&h.0).unwrap();
        assert_eq!(h.listed("kite"), ["Docs/New/deep/kite two.txt", "Docs/Old b/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);

        // Another folder takes a name that is known already.
        fs::rename(h.at("Docs/Old b"), h.at("Docs/x")).unwrap();
        fs::rename(h.at("Docs/New"), h.at("Docs/Old b")).unwrap();
        assert!(h.changed(&["Docs"], &["Docs/x", "Docs/Old b"]));
        assert_eq!(h.listed("kite"), ["Docs/Old b/deep/kite two.txt", "Docs/x/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);

        // A folder goes with all that is in it, and comes back empty.
        fs::remove_dir_all(h.at("Docs/Old b")).unwrap();
        assert!(h.changed(&["Docs", "Docs/Old b", "Docs/Old b/deep"], &[]));
        fs::create_dir(h.at("Docs/Old b")).unwrap();
        assert!(h.changed(&["Docs"], &["Docs/Old b"]));
        assert_eq!(h.listed("kite"), ["Docs/x/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);
        assert_eq!(h.find("kite three", Want::default()), ["Docs/x/kite three.txt"]);
    }

    /// Such as the folder for programs, before the first one is installed.
    #[test]
    fn a_place_to_begin_at_may_come_later() {
        let h = Home::new("begin");
        h.file("a kite.txt");
        let hidden = h.at(".local/Programs");
        index::write(&h.0, vec![hidden.clone(), h.1.clone()]).unwrap();
        h.file(".local/Programs/Kite/kite.exe");
        let changed = Changed { folders: [h.at(".local")].into(), new: [hidden.clone()].into() };
        assert!(apply(&h.0, Walk::new(vec![hidden, h.1.clone()]), &changed).unwrap());
        assert_eq!(h.listed("kite"), [".local/Programs/Kite/kite.exe", "a kite.txt"]);
    }

    #[test]
    fn many_changes_become_part_of_the_first_list() {
        let h = Home::new("merge");
        h.file("Docs/a kite.txt");
        h.list();
        let long = "a long name that takes some room ".repeat(5);
        for i in 0..3500 {
            h.file(&format!("More/{}/{long}{i}", i % 7));
        }
        fs::rename(h.at("Docs"), h.at("Papers")).unwrap();
        assert!(h.changed(&["", "More"], &["More", "Papers"]));
        assert!(!path(&h.0).exists());
        assert_eq!((h.listed("kite"), h.listed("long name").len()), (vec!["Papers/a kite.txt".to_string()], 3500));
        fs::remove_dir_all(h.at("More")).unwrap();
        assert!(h.changed(&["", "More"], &[]));
        assert_eq!(h.listed("long name").len(), 0);
    }

    #[test]
    fn state_is_kept() {
        let h = Home::new("state");
        let s = State { listed: 7, drives: vec![("C:/".into(), Some((134429219512712825, 176499080))), ("/run/media/My stick".into(), None)] };
        s.write(&h.0).unwrap();
        assert_eq!(State::read(&h.0), Some(s));
    }

    /// As Windows itself tells it. Skipped on a drive that keeps no notes.
    #[cfg(windows)]
    #[test]
    fn the_drive_tells_what_changed() {
        let h = Home::new("told");
        h.file("Docs/Old/kite one.txt");
        let mut s = h.list();
        if s.drives[0].1.is_none() {
            return;
        }
        let follow = |s: &mut State| super::follow(&h.0, vec![h.1.clone()], s).unwrap();
        h.file("Docs/Новый/kite ünï.txt");
        fs::rename(h.at("Docs/Old"), h.at("Docs/Renamed")).unwrap();
        assert!(follow(&mut s));
        assert_eq!(h.listed("kite"), ["Docs/Renamed/kite one.txt", "Docs/Новый/kite ünï.txt"]);
        fs::remove_file(h.at("Docs/Renamed/kite one.txt")).unwrap();
        assert!(follow(&mut s));
        assert_eq!(h.find("kite", Want::default()), ["Docs/Новый/kite ünï.txt"]);
        assert!(!follow(&mut s));
        // Notes that were begun anew say nothing about before.
        s.drives[0].1.as_mut().unwrap().0 += 1;
        assert!(super::follow(&h.0, vec![h.1.clone()], &mut s).is_err());
    }
}
