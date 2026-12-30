//! Listing every file.
//!
//! There are two lists. The first holds what people make and look for, and is
//! small. The second holds the rest: hidden folders, what programs keep and
//! build, and the system. The first one is made, kept fresh and searched before
//! the second.

use super::list::{self, AGAIN, Out, Part, Paths, Sort, UNKNOWN};
use super::news::{self, State};
use super::{helping, same};
use crate::kinds::Kind;
use crate::{dirs, os};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const OWN: &str = "own";
pub const REST: &str = "rest";

/// Folders that programs fill, which say so with a file of this name.
const MARKS: [&str; 2] = ["CACHEDIR.TAG", "pyvenv.cfg"];
/// Those that don't say so.
pub const FILLED: [&str; 8] = ["node_modules", "target", "__pycache__", "site-packages", "vendor", "dist", "build", "snap"];
/// What only one program can make sense of: many thousands of pieces with
/// numbers for names. These are in no list.
pub const PIECES: [&str; 4] = ["/.git/objects", "/.git/lfs", "/repo/objects", "/.snapshots"];
/// Folders with what is set on this computer, which people do write.
pub const SET: [&str; 2] = ["etc", "usr/local/etc"];
/// Folders at the top of a Linux that belong to it or to programs.
pub const SYSTEM: [&str; 17] = ["usr", "etc", "var", "opt", "lib", "lib64", "lib32", "libx32", "bin", "sbin", "boot", "efi", "root", "nix", "gnu", "snap", "tmp"];
/// What the user leaves out as well: names, or whole paths.
static LEFT_OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Say what to leave out. True when that is something new.
pub fn leave_out(v: &[&str]) -> bool {
    let v: Vec<String> = v.iter().map(|p| dirs::long(p)).collect();
    let mut old = LEFT_OUT.lock().unwrap();
    std::mem::replace(&mut *old, v.clone()) != v
}

// ---- where to look -----------------------------------------------------------

/// How to know that something came or went in a folder.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tells {
    /// The drive writes it down.
    Drive,
    /// The folder has another time then.
    Time,
    /// The same, but asking takes long.
    Far,
    /// Only by reading it again.
    Nothing,
}

/// A place to begin at.
#[derive(Clone, PartialEq, Debug)]
pub struct Root {
    pub path: String,
    pub tells: Tells,
    /// Whether the first list is for it.
    pub own: bool,
}

/// All of them, the first one last, and folders not to enter.
#[derive(Default, Debug)]
pub struct Roots {
    pub all: Vec<Root>,
    pub stops: Vec<String>,
}

/// What is in a folder.
pub struct Seen {
    pub names: Vec<u8>,
    /// The folders to go on with for the same list.
    pub inner: Vec<String>,
    pub time: u64,
    /// It is one for the other list.
    pub other: bool,
}

pub struct Walk {
    pub roots: Roots,
    left: Vec<String>,
    /// Whether every place tells in the same way, which is the usual case.
    alike: bool,
    ends: Mutex<HashMap<String, usize>>,
    count: AtomicUsize,
}

fn time(dir: &str) -> Option<u64> {
    let t = std::fs::metadata(dir).ok()?.modified().ok()?;
    Some(t.duration_since(UNIX_EPOCH).map_or(AGAIN + 1, |d| d.as_nanos() as u64))
}

impl Walk {
    pub fn new(mut roots: Roots) -> Walk {
        let left: Vec<String> = LEFT_OUT.lock().unwrap().iter().filter(|l| !l.is_empty()).cloned().collect();
        roots.all.retain(|r| !left.iter().any(|l| same(l, r.path.trim_end_matches('/'))));
        let alike = roots.all.windows(2).all(|r| r[0].tells == r[1].tells);
        Walk { roots, left, alike, ends: Mutex::default(), count: AtomicUsize::new(0) }
    }

    pub fn is_root(&self, dir: &str) -> bool {
        self.roots.all.iter().any(|r| same(&r.path, dir))
    }

    pub fn tells(&self, dir: &str) -> Tells {
        let all = &self.roots.all;
        let of = if self.alike { all.first() } else { all.iter().filter(|r| super::within(dir, &r.path)).max_by_key(|r| r.path.len()) };
        of.map_or(Tells::Nothing, |r| r.tells)
    }

    /// When a folder changed, as far as that says something.
    pub fn time(&self, dir: &str) -> Option<u64> {
        match self.tells(dir) {
            Tells::Time | Tells::Far => time(dir),
            _ => Some(UNKNOWN),
        }
    }

    fn enters(&self, path: &str, name: &str) -> bool {
        !self.left.iter().any(|l| same(l, if l.contains('/') { path } else { name }))
            && !self.is_root(path)
            && !self.roots.stops.iter().any(|s| same(s, path))
            && !PIECES.iter().any(|p| path.ends_with(p))
            && !os::files::noise(path)
    }

    /// Whether a folder in one of the first list is for the second.
    fn is_rest(path: &str, name: &str, hidden: bool) -> bool {
        hidden || FILLED.contains(&name) || os::files::system(path)
    }

    /// Read a folder for one of the lists.
    pub fn read(&self, dir: &str, list: &str) -> Option<Seen> {
        // Before reading it: what comes meanwhile gives it another time.
        let mut time = self.time(dir)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        if time != UNKNOWN && time.abs_diff(now) < 2_000_000_000 {
            time = AGAIN;
        }
        let own = list == OWN;
        let (mut names, mut inner) = (Vec::new(), Vec::new());
        let base = dir.trim_end_matches('/');
        let mut count = 0;
        let mut ends: Vec<String> = Vec::new();
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let f = e.file_name();
            let Some(f) = f.to_str().filter(|f| !f.contains('\n')) else { continue };
            if own && MARKS.contains(&f) && !self.is_root(dir) {
                return Some(Seen { names: Vec::new(), inner: Vec::new(), time, other: true });
            }
            let hidden = os::files::hidden(&e, f);
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            list::put_line(&mut names, f, is_dir, hidden);
            count += 1;
            if is_dir {
                let path = format!("{base}/{f}");
                if !(own && Walk::is_rest(&path, f, hidden)) && self.enters(&path, f) {
                    inner.push(path);
                }
            } else if let Some((_, end)) = f.rsplit_once('.').filter(|p| own && !hidden && (2..=9).contains(&p.1.len())) {
                ends.push(end.to_lowercase());
            }
        }
        self.count.fetch_add(count, Relaxed);
        if !ends.is_empty() {
            let mut all = self.ends.lock().unwrap();
            ends.into_iter().for_each(|e| *all.entry(e).or_default() += 1);
        }
        Some(Seen { names, inner, time, other: false })
    }

    /// These folders and all below them, on several threads, the last ones
    /// first. Gives how much there was.
    pub fn all(&self, list: &str, tops: Vec<(String, Sort)>, out: &mut Out) -> io::Result<usize> {
        struct Todo {
            left: Vec<(String, Sort)>,
            busy: usize,
        }
        let before = self.count.load(Relaxed);
        let todo = Mutex::new(Todo { left: tops, busy: 0 });
        // Where there is no room for more, there is nothing more to look at.
        let end = AtomicBool::new(out.is_full());
        let (more, out) = (Condvar::new(), Mutex::new((out, Ok(()))));
        let work = || {
            let mut block = Vec::new();
            let hand = |block: &mut Vec<u8>| {
                let mut o = out.lock().unwrap();
                if o.1.is_ok() {
                    o.1 = o.0.block(block);
                }
                block.clear();
                if o.1.is_err() || o.0.is_full() {
                    end.store(true, Relaxed);
                }
            };
            let mut t = todo.lock().unwrap();
            loop {
                let Some((dir, sort)) = t.left.pop() else {
                    if t.busy == 0 {
                        break;
                    }
                    t = more.wait(t).unwrap();
                    continue;
                };
                t.busy += 1;
                drop(t);
                let mut inner = Vec::new();
                if !end.load(Relaxed) && !dir.contains('\n') && let Some(s) = self.read(&dir, list) {
                    list::put(&mut block, &Part { sort: if s.other { Sort::Other } else { sort }, dir: &dir, time: s.time, names: &s.names });
                    if list::full(&block) {
                        hand(&mut block);
                    }
                    inner = s.inner;
                }
                t = todo.lock().unwrap();
                t.busy -= 1;
                // Somebody waits only when there is less to do than threads.
                if inner.len() > 1 || t.busy == 0 {
                    more.notify_all();
                }
                t.left.extend(inner.into_iter().map(|i| (i, Sort::Plain)));
            }
            drop(t);
            hand(&mut block);
        };
        std::thread::scope(|s| {
            for _ in 1..threads() {
                let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn_scoped(s, || {
                    sys::lower_priority();
                    helping(&work);
                });
            }
            work();
        });
        out.into_inner().unwrap().1?;
        Ok(self.count.load(Relaxed) - before)
    }

    /// Where the second list begins: what the first one leaves to it.
    pub fn rest(&self, base: &Path) -> io::Result<Paths> {
        let mut v: Paths = self.roots.all.iter().filter(|r| !r.own).map(|r| r.path.clone()).collect();
        news::counted(base, OWN, |p| {
            if p.sort == Sort::Other {
                v.insert(p.dir.into());
            }
            for l in list::lines(p.names).filter(|l| l.dir) {
                let Ok(name) = std::str::from_utf8(l.name) else { continue };
                // Most are not, which is told without making a path.
                if l.hidden || FILLED.contains(&name) || os::files::system_name(name) {
                    let path = format!("{}/{name}", p.dir.trim_end_matches('/'));
                    if Walk::is_rest(&path, name, l.hidden) && self.enters(&path, name) {
                        v.insert(path);
                    }
                }
            }
        })?;
        Ok(v)
    }

    pub fn own(&self) -> Paths {
        self.roots.all.iter().filter(|r| r.own).map(|r| r.path.clone()).collect()
    }
}

/// Whether a folder or one above it is for the second list, as far as names
/// tell.
pub fn is_rest(path: &str) -> bool {
    path.match_indices('/').map(|m| &path[..m.0]).chain([path]).any(|p| {
        let name = dirs::name(p);
        Walk::is_rest(p, name, name.starts_with('.'))
    })
}

/// Listing is mostly waiting for the drive, which does several things at once.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4)
}

// ---- making them -------------------------------------------------------------

/// Lists every file for `find`, and says when the first list is there. Waits
/// when somebody else is changing the lists, as what to leave out may be new.
pub fn build_index(ready: impl FnOnce()) -> io::Result<()> {
    let mut held = news::STATES.lock().unwrap();
    *held = None;
    *held = Some(write(&dirs::cache(), os::files::roots(), || {
        *ENDINGS.lock().unwrap() = None;
        ready();
    })?);
    os::files::list_guests(true);
    super::inside::renew();
    Ok(())
}

pub fn write(base: &Path, roots: Roots, ready: impl FnOnce()) -> io::Result<[State; 2]> {
    tidy(base);
    let walk = Walk::new(roots);
    // What changes from here on is told by the drives, as far as they do that.
    let state = State::now(&walk.roots);
    let make = |list: &str, tops: Vec<(String, Sort)>| {
        let mut out = Out::new(base, list)?;
        walk.all(list, tops, &mut out)?;
        out.finish(&list::path(base, list))?;
        let _ = std::fs::remove_file(list::news_path(base, list));
        state.write(base, list)
    };
    make(OWN, walk.roots.all.iter().filter(|r| r.own).map(|r| (r.path.clone(), Sort::Top)).collect())?;
    let ends = std::mem::take(&mut *walk.ends.lock().unwrap());
    let _ = dirs::write(&base.join("endings"), usual(ends).join(" ").as_bytes());
    ready();
    // The last ones are listed first: they are more likely to be looked for,
    // if there is no room for all.
    let home = dirs::text(&dirs::home());
    let mut rest: Vec<String> = walk.rest(base)?.into_iter().collect();
    rest.sort_by_cached_key(|p| (super::within(p, &home), !FILLED.contains(&dirs::name(p)), p.clone()));
    make(REST, rest.into_iter().map(|p| (p, Sort::Top)).collect())?;
    Ok([state.clone(), state])
}

/// Remove what was left when this was ended in the middle of its work, and the
/// lists of older versions.
fn tidy(base: &Path) {
    let _ = std::fs::remove_dir_all(base.join("texts"));
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 600));
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if ["files", "files-new", "files-at"].contains(&name) || (name.contains(".part") && old(&e)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

// ---- how the user's files end ------------------------------------------------

/// What to offer before the files were listed.
const COMMON: &str = "pdf docx doc odt xlsx csv pptx txt md png jpg svg gif webp mp4 mkv mp3 flac zip iso json appimage epub";
static ENDINGS: Mutex<Option<Arc<Vec<String>>>> = Mutex::new(None);

/// The endings most common among the user's own files.
pub fn endings() -> Arc<Vec<String>> {
    let read = || {
        let found = std::fs::read_to_string(dirs::cache().join("endings")).unwrap_or_default();
        let list = if found.is_empty() { COMMON } else { &found };
        Arc::new(list.split_whitespace().map(String::from).collect())
    };
    ENDINGS.lock().unwrap().get_or_insert_with(read).clone()
}

/// The few most common endings of each kind, so that a thousand pictures
/// don't hide the three films.
fn usual(ends: HashMap<String, usize>) -> Vec<String> {
    let mut ends: Vec<(String, usize)> = ends.into_iter().collect();
    ends.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Kind::ALL.iter().flat_map(|k| ends.iter().filter(|e| Kind::of(&e.0) == Some(*k)).take(6)).map(|e| e.0.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_offered() {
        let many = ["rs", "py", "js", "c", "go", "sh", "lua", "css"].map(|e| (e.to_string(), 900));
        let ends = many.into_iter().chain([("mkv".into(), 3), ("pdf".into(), 1), ("odd".into(), 5000)]).collect();
        assert_eq!(usual(ends), ["pdf", "mkv", "c", "css", "go", "js", "lua", "py"]);
    }

    /// What there is no room for is not even looked at.
    #[test]
    fn a_list_ends_where_its_room_does() {
        let s = super::super::scene::Scene::new("room", Tells::Time);
        (0..300).for_each(|i| s.file(&format!("Docs/{i}/some kite.txt")));
        let listed = |most: Option<u64>| {
            let mut out = Out::new(&s.base, "own").unwrap();
            if let Some(m) = most {
                out = out.most(m);
            }
            s.walk().all(OWN, vec![(s.home.clone(), Sort::Top)], &mut out).unwrap()
        };
        assert_eq!(listed(None), 601);
        assert_eq!(listed(Some(0)), 0);
    }

    #[test]
    fn half_made_lists_do_not_stay() {
        let base = std::env::temp_dir().join(format!("zeph-half-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        for (name, age) in [("own.part1", 900), ("rest.part2", 5), ("own.list", 900), ("files", 5)] {
            let f = std::fs::File::create(base.join(name)).unwrap();
            f.set_modified(SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        }
        tidy(&base);
        assert_eq!(["own.part1", "rest.part2", "own.list", "files"].map(|n| base.join(n).exists()), [false, true, true, false]);
        std::fs::remove_dir_all(base).unwrap();
    }
}
