//! Lists of what is in files, kept ready to be searched: what they say about
//! themselves, and the text in pictures.
//!
//! They have the form of the other two: a part for each folder with such files,
//! a line for each of them. It begins with a stamp, which is another one when
//! the file changed. A file that says nothing has only its stamp, to be left
//! alone.
//!
//! They are made from the first one, by one thread that has time: folders whose
//! names are still the same are not even looked at, and in the others only files
//! with another stamp are read. It can end anywhere, and goes on from there the
//! next time.

use super::index::{OWN, Tells, Walk};
use super::list::{self, AGAIN, List, Out, Part, Quick, Sort, Told, lines, parts, put};
use super::{news, text, within};
use crate::{dirs, os, time};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Files that were changed without their folder telling are looked for this
/// often, in seconds.
pub const HOUR: u64 = 3600;
/// So long is known what was on a drive that is not there now.
pub const MONTH: u64 = 30 * 86400;
/// What was read is written down when it is this much.
const MUCH: usize = 512 << 10;
/// And after so long, at first. Then it takes twice as long each time.
const SOON: Duration = Duration::from_secs(4);

/// Takes from files what is put in a list.
pub trait Taker {
    const LIST: &'static str;
    /// What was read is written down after so long, or sooner.
    const LONG: Duration;

    /// Another one has all files read again.
    fn version(&self) -> u64;

    /// Whether files that end like this may say something.
    fn may(&self, end: &str) -> bool;

    /// Put what a file says at the end of the list, without a new line. False
    /// when it was told to stop before all of it was known. One that would
    /// have to be fetched from somewhere says nothing.
    fn take(&mut self, path: &str, name: &str, out: &mut Vec<u8>, stop: &dyn Fn() -> bool) -> bool;
}

// ---- lines -------------------------------------------------------------------

/// A stamp has as many characters, none of which anybody types.
pub const STAMP: usize = 16;

fn quick(b: &[&[u8]]) -> u64 {
    let mut h = Quick::default();
    b.iter().for_each(|b| h.write(b));
    h.finish()
}

/// When the file changed, in seconds, and something that differs when its name,
/// its length, a part of that second or the version does.
fn stamp(name: &str, m: &std::fs::Metadata, version: u64) -> [u8; STAMP] {
    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    let (len, part, version) = (m.len().to_le_bytes(), at.subsec_nanos().to_le_bytes(), version.to_le_bytes());
    // The first version did not count.
    let of = [name.as_bytes(), &len, &part, &version];
    let n = at.as_secs() << 32 | quick(&of[..if version == 1u64.to_le_bytes() { 3 } else { 4 }]) & 0xffff_ffff;
    std::array::from_fn(|i| 0x10 | (n >> (60 - i * 4) & 15) as u8)
}

/// When a file changed, in seconds, by its line.
pub fn when(l: &[u8]) -> Option<u64> {
    Some(l.get(..STAMP / 2)?.iter().fold(0, |n, c| n << 4 | (c & 15) as u64))
}

// ---- keeping it ----------------------------------------------------------------

/// How many searches are under way, which go first.
static SEARCHES: AtomicUsize = AtomicUsize::new(0);

/// Somebody searches for as long as this is there.
pub struct Searching;

impl Searching {
    pub fn begin() -> Searching {
        SEARCHES.fetch_add(1, Relaxed);
        Searching
    }
}

impl Drop for Searching {
    fn drop(&mut self) {
        SEARCHES.fetch_sub(1, Relaxed);
    }
}

/// How it is with one of these lists.
pub struct Kept {
    list: &'static str,
    on: AtomicBool,
    /// Held by who reads the files.
    busy: Mutex<()>,
    /// The list of files is another one since this one was compared to it.
    /// Nobody knows, after a start.
    changed: AtomicBool,
}

impl Kept {
    pub const fn new(list: &'static str, on: bool) -> Kept {
        Kept { list, on: AtomicBool::new(on), busy: Mutex::new(()), changed: AtomicBool::new(true) }
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Relaxed)
    }

    /// Whether it is kept at all. What there is goes when it is not. Says
    /// whether that is new.
    pub fn keep(&self, on: bool) -> bool {
        let was = self.on.swap(on, Relaxed);
        if was && !on {
            self.clear();
        }
        was != on
    }

    /// Remove the list, unless somebody works on it, who does it afterwards.
    fn clear(&self) {
        let Ok(_held) = self.busy.try_lock() else { return };
        let base = dirs::cache();
        for p in [list::path(&base, self.list), list::news_path(&base, self.list), State::path(&base, self.list)] {
            let _ = std::fs::remove_file(p);
        }
        self.changed.store(true, Relaxed);
    }

    /// Read what is new, until `halt` says so. `changed` says that the list of
    /// files is another one. True when there is more to find.
    pub fn read<T: Taker>(&self, t: &mut T, changed: bool, halt: &dyn Fn() -> bool) -> bool {
        self.changed.fetch_or(changed, Relaxed);
        if !self.is_on() {
            // Those of an earlier start.
            if State::path(&dirs::cache(), self.list).is_file() {
                self.clear();
            }
            return false;
        }
        let mut new = false;
        {
            let Ok(_held) = self.busy.try_lock() else { return false };
            let stop = || {
                while SEARCHES.load(Relaxed) > 0 && self.is_on() {
                    std::thread::sleep(Duration::from_millis(20));
                }
                !self.is_on() || halt()
            };
            loop {
                let changed = self.changed.swap(false, Relaxed);
                let begun = Instant::now();
                // What was made just now comes first, however much is left.
                let anew = || self.changed.load(Relaxed) && begun.elapsed() > T::LONG;
                let r = keep(&dirs::cache(), &Walk::new(os::files::roots()), t, changed, &|| anew() || stop());
                new |= matches!(r, Ok(true));
                if r.is_err() || stop() {
                    // It is not done.
                    self.changed.store(true, Relaxed);
                    break;
                }
                if !self.changed.load(Relaxed) {
                    break;
                }
            }
        }
        if !self.is_on() {
            self.clear();
        }
        new
    }

    /// Whether everything was read once, so that only little is left to do.
    pub fn is_whole(&self) -> bool {
        !self.is_on() || State::read(&dirs::cache(), self.list).checked > 0
    }
}

/// When every file was looked at, and the places that were known, with when
/// they were last there.
#[derive(Default)]
pub struct State {
    pub checked: u64,
    pub places: Vec<(u64, String)>,
}

impl State {
    fn path(base: &Path, list: &str) -> PathBuf {
        base.join(format!("{list}.at"))
    }

    pub fn read(base: &Path, list: &str) -> State {
        let text = std::fs::read_to_string(State::path(base, list)).unwrap_or_default();
        let mut lines = text.lines();
        let checked = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
        State { checked, places: lines.filter_map(|l| l.split_once(' ')).filter_map(|(t, p)| Some((t.parse().ok()?, p.to_string()))).collect() }
    }

    pub fn write(&self, base: &Path, list: &str) -> io::Result<()> {
        let places: String = self.places.iter().map(|(t, p)| format!("{t} {p}\n")).collect();
        dirs::write(&State::path(base, list), format!("{}\n{places}", self.checked).as_bytes())
    }

    /// Note which places are there now.
    fn see(&mut self, walk: &Walk) {
        let now = time::now();
        self.places.retain(|p| now.saturating_sub(p.0) < MONTH && !walk.is_root(&p.1));
        self.places.extend(walk.roots.all.iter().map(|r| (now, r.path.clone())));
    }

    /// Whether a folder is on a drive that was taken out.
    fn is_away(&self, walk: &Walk, dir: &str) -> bool {
        let of = self.places.iter().map(|p| p.1.as_str()).filter(|p| within(dir, p)).max_by_key(|p| p.len());
        of.is_some_and(|p| !walk.is_root(p) && !Path::new(p).exists())
    }
}

/// Which names are worth it. There are far fewer endings than files.
#[derive(Default)]
struct Ends(HashMap<String, bool>);

impl Ends {
    fn may(&mut self, t: &impl Taker, name: &str) -> bool {
        let end = text::ending(name);
        if let Some(m) = self.0.get(end) {
            return *m;
        }
        let may = t.may(&end.to_lowercase());
        self.0.insert(end.into(), may);
        may
    }

    /// A number for the files of a folder that may say something, or none when
    /// there are none. It is another one when the folder changed.
    fn count(&mut self, t: &impl Taker, p: &Part) -> Option<u64> {
        let (mut all, mut any) = (0u64, false);
        for l in lines(p.names).filter(|l| !l.dir && !l.hidden) {
            if std::str::from_utf8(l.name).is_ok_and(|n| self.may(t, n)) {
                any = true;
                // They may come in any order.
                all = all.wrapping_add(quick(&[l.name]));
            }
        }
        any.then(|| quick(&[&all.to_le_bytes(), &p.time.to_le_bytes(), &t.version().to_le_bytes()]).max(AGAIN + 1))
    }
}

type Folders = HashMap<u64, u64, BuildHasherDefault<Quick>>;

/// Bring the list to where the first one is. True when it is another one then.
pub fn keep<T: Taker>(base: &Path, walk: &Walk, t: &mut T, changed: bool, stop: &dyn Fn() -> bool) -> io::Result<bool> {
    let mut state = State::read(base, T::LIST);
    let full = time::now().checked_sub(state.checked).is_none_or(|t| t > HOUR);
    if !changed && !full {
        return Ok(false);
    }
    let path = list::path(base, T::LIST);
    if !path.is_file() {
        let _ = std::fs::remove_file(list::news_path(base, T::LIST));
        Out::new(base, T::LIST)?.finish(&path)?;
    }
    state.see(walk);
    let mut ends = Ends::default();
    // The folders that count, by a number instead of their path.
    let mut left = Folders::default();
    news::counted(base, OWN, |p| {
        if walk.tells(p.dir) != Tells::Far && let Some(n) = ends.count(t, &p) {
            left.insert(quick(&[p.dir.as_bytes()]), n);
        }
    })?;

    let mut pen = Pen { base, list: T::LIST, text: Vec::new(), last: Instant::now(), wait: SOON.min(T::LONG), new: false, full: false };
    let mut done = Ok(true);
    let news = std::fs::read(list::news_path(base, T::LIST)).unwrap_or_default();
    let main = match List::open(&path) {
        Ok(l) => l,
        Err(e) => {
            // One that is broken is made anew the next time.
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
    };
    pen.full = main.is_full(base, T::LIST);
    news::each(&main, &news, &mut |p| {
        if !matches!(done, Ok(true)) {
            return;
        }
        match left.remove(&quick(&[p.dir.as_bytes()])) {
            None if state.is_away(walk, p.dir) => {}
            None => pen.put(&Part { sort: Sort::Gone, dir: p.dir, time: 0, names: b"" }, true),
            Some(n) if n == p.time && !full => {}
            Some(n) => done = pen.folder(p.dir, n, Some(&p), t, &mut ends, stop),
        }
    })?;
    drop(main);
    if !done? {
        pen.save()?;
        return Ok(pen.new);
    }
    if !left.is_empty() {
        let mut new: Vec<(bool, u64, String)> = Vec::new();
        let home = dirs::text(&dirs::home());
        news::counted(base, OWN, |p| {
            if left.contains_key(&quick(&[p.dir.as_bytes()])) {
                new.push((within(p.dir, &home), p.time, p.dir.into()));
            }
        })?;
        // The user's own first, then what changed last.
        new.sort_unstable_by(|a, b| b.cmp(a));
        for (_, _, dir) in new {
            if pen.full {
                break;
            }
            let n = left.get(&quick(&[dir.as_bytes()])).copied().unwrap_or(AGAIN);
            if !pen.folder(&dir, n, None, t, &mut ends, stop)? {
                pen.save()?;
                return Ok(pen.new);
            }
        }
    }
    pen.save()?;
    if full {
        state.checked = time::now();
    }
    state.write(base, T::LIST)?;
    Ok(pen.new)
}

/// Writes down what is read, in steps.
struct Pen<'a> {
    base: &'a Path,
    list: &'static str,
    text: Vec<u8>,
    last: Instant,
    wait: Duration,
    /// Something can be found, or not any more, that was different before.
    new: bool,
    /// There is no room for more folders.
    full: bool,
}

impl Pen<'_> {
    fn put(&mut self, p: &Part, new: bool) {
        put(&mut self.text, p);
        self.new |= new;
    }

    /// Read one folder, of which something may be known. False when it was
    /// told to stop.
    fn folder<T: Taker>(&mut self, dir: &str, time: u64, old: Option<&Part>, t: &mut T, ends: &mut Ends, stop: &dyn Fn() -> bool) -> io::Result<bool> {
        let mut names = old.map_or(Vec::new(), |p| p.names.to_vec());
        loop {
            let (now, whole) = read(dir, &names, t, ends, &|| self.last.elapsed() > self.wait, stop);
            let same = old.is_some_and(|p| p.names == now);
            if !(whole && same && old.is_some_and(|p| p.time == time)) {
                self.put(&Part { sort: Sort::Plain, dir, time: if whole { time } else { AGAIN }, names: &now }, !same);
            }
            if whole {
                break;
            }
            if stop() {
                return Ok(false);
            }
            // A folder with very many of them.
            self.save()?;
            self.wait = (self.wait * 2).min(T::LONG);
            names = now;
        }
        if self.text.len() > MUCH || self.last.elapsed() > self.wait {
            self.save()?;
            self.wait = (self.wait * 2).min(T::LONG);
        }
        Ok(true)
    }

    fn save(&mut self) -> io::Result<()> {
        self.last = Instant::now();
        if self.text.is_empty() {
            return Ok(());
        }
        let path = list::news_path(self.base, self.list);
        let old = std::fs::read(&path).unwrap_or_default();
        let mut news = Vec::with_capacity(old.len() + self.text.len());
        let told = Told::by(&self.text);
        parts(&old).filter(|p| !told.has(p.dir)).for_each(|p| put(&mut news, &p));
        drop(told);
        news.append(&mut self.text);
        let main = list::path(self.base, self.list);
        // A large list is not to be written again and again as it grows.
        if news.len() <= news::SMALL.max(std::fs::metadata(&main)?.len() as usize / 4) {
            return dirs::write(&path, &news);
        }
        news::merge(self.base, self.list, &List::open(&main)?, &news, None)?;
        self.full = List::open(&main)?.is_full(self.base, self.list);
        Ok(())
    }
}

/// The lines for the files in a folder, taken from the old ones where nothing
/// changed. When told to stop, or after a file when it is `late`, with those
/// that are left of them, and false.
fn read(dir: &str, old: &[u8], t: &mut impl Taker, ends: &mut Ends, late: &dyn Fn() -> bool, stop: &dyn Fn() -> bool) -> (Vec<u8>, bool) {
    let mut had: HashMap<&[u8], &[u8]> = old.split(|c| *c == b'\n').filter_map(|l| Some((l.get(..STAMP)?, l))).collect();
    let (mut out, mut whole) = (Vec::with_capacity(old.len()), true);
    let base = dir.trim_end_matches('/');
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str().filter(|n| !n.contains('\n') && ends.may(t, n)) else { continue };
        if !e.file_type().is_ok_and(|t| t.is_file()) || os::files::hidden(&e, name) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let stamp = stamp(name, &m, t.version());
        if let Some(l) = had.remove(&stamp[..]) {
            out.extend(l);
            out.push(b'\n');
            continue;
        }
        if late() || stop() {
            whole = false;
            break;
        }
        let from = out.len();
        out.extend(stamp);
        if !t.take(&format!("{base}/{name}"), name, &mut out, stop) {
            out.truncate(from);
            whole = false;
            break;
        }
        out.push(b'\n');
    }
    if !whole {
        // What is known by now takes the place of what was known before.
        let name = |l: &'_ [u8]| quick(&[l[STAMP..].split(|c| *c == 0).next().unwrap_or(b"")]);
        let new: HashSet<u64> = out.split(|c| *c == b'\n').filter(|l| l.len() > STAMP).map(name).collect();
        for l in had.into_values().filter(|l| !new.contains(&name(l))) {
            out.extend(l);
            out.push(b'\n');
        }
    }
    (out, whole)
}
