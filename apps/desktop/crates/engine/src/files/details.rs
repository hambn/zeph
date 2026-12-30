//! What files say about themselves, kept ready to be searched.
//!
//! Reading that from ten thousand photos takes a while, and finding a song by
//! who sings it should not. So there is a third list, in the form of the other
//! two: a part for each folder with such files, a line for each of them. It
//! begins with a stamp, which is another one when the file changed, and goes on
//! with its name, what a row shows of it, and what is only searched. Those with
//! letters beyond ASCII are followed by the same in plain ones, in the same
//! order. A file that says nothing has only its stamp, to be left alone.
//!
//! The list is made from the first one, by one thread that has time: folders
//! whose names are still the same are not even looked at, and in the others
//! only files with another stamp are read. It can end anywhere, and goes on
//! from there the next time.

use super::index::{OWN, Tells, Walk};
use super::list::{self, AGAIN, List, Out, Part, Quick, Sort, Told, lines, parts, put};
use super::{news, tags, text, within};
use crate::{dirs, os, search, time};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const LIST: &str = "details";
/// Another one here has all files read again, when more is taken from them.
const VERSION: u64 = 1;
/// Files that were changed without their folder telling are looked for this
/// often, in seconds.
const HOUR: u64 = 3600;
/// So long is known what was on a drive that is not there now.
const MONTH: u64 = 30 * 86400;
/// What was read is written down when it is this much, or after so long.
const MUCH: usize = 512 << 10;
const LONG: Duration = Duration::from_secs(20);

// ---- lines -------------------------------------------------------------------

/// Between two parts of a line.
const NEXT: char = '\0';
/// A stamp has as many characters, none of which anybody types.
const STAMP: usize = 16;

fn quick(b: &[&[u8]]) -> u64 {
    let mut h = Quick::default();
    b.iter().for_each(|b| h.write(b));
    h.finish()
}

/// When the file changed, in seconds, and something that differs when its name,
/// its length or a part of that second does.
fn stamp(name: &str, m: &std::fs::Metadata) -> [u8; STAMP] {
    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    let n = at.as_secs() << 32 | quick(&[name.as_bytes(), &m.len().to_le_bytes(), &at.subsec_nanos().to_le_bytes()]) & 0xffff_ffff;
    std::array::from_fn(|i| 0x10 | (n >> (60 - i * 4) & 15) as u8)
}

/// One file that says something.
pub struct Line<'a> {
    /// When it changed, in seconds.
    pub time: u64,
    pub name: &'a str,
    pub shown: &'a str,
    pub more: &'a str,
    /// The three in small letters without accents, unless changing the case is
    /// all there is to do.
    pub plain: Option<[&'a str; 3]>,
}

impl<'a> Line<'a> {
    pub fn of(l: &'a [u8]) -> Option<Line<'a>> {
        let time = l.get(..STAMP / 2)?.iter().fold(0, |n, c| n << 4 | (c & 15) as u64);
        let mut p = std::str::from_utf8(l.get(STAMP..)?).ok()?.split(NEXT);
        let (name, shown, more) = (p.next()?, p.next()?, p.next()?);
        Some(Line { time, name, shown, more, plain: p.next().and_then(|n| Some([n, p.next()?, p.next()?])) })
    }
}

fn put_tags(out: &mut Vec<u8>, name: &str, t: &tags::Tags) {
    let (shown, more) = t.lines();
    let all = [name, &shown, &more].join("\0");
    out.extend(all.as_bytes());
    if !all.is_ascii() {
        for p in [name, &shown, &more] {
            out.push(NEXT as u8);
            out.extend(search::fold(p).into_bytes());
        }
    }
}

// ---- keeping it ----------------------------------------------------------------

static ON: AtomicBool = AtomicBool::new(true);
/// Held by who reads the files.
static BUSY: Mutex<()> = Mutex::new(());
/// The list of files is another one since the details were compared to it.
/// Nobody knows, after a start.
static CHANGED: AtomicBool = AtomicBool::new(true);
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

/// Whether details are kept at all. What there is goes when they are not.
pub fn keep_details(on: bool) {
    if ON.swap(on, Relaxed) && !on {
        clear();
    }
}

/// Remove the list, unless somebody works on it, who does it afterwards.
fn clear() {
    let Ok(_held) = BUSY.try_lock() else { return };
    let base = dirs::cache();
    for p in [list::path(&base, LIST), list::news_path(&base, LIST), State::path(&base)] {
        let _ = std::fs::remove_file(p);
    }
    CHANGED.store(true, Relaxed);
}

/// Read what is new. `changed` says that the list of files is another one. This
/// can take minutes the first time. True when there is more to find.
pub fn read_details(changed: bool) -> bool {
    CHANGED.fetch_or(changed, Relaxed);
    if !ON.load(Relaxed) {
        // Those of an earlier start.
        if State::path(&dirs::cache()).is_file() {
            clear();
        }
        return false;
    }
    let mut new = false;
    {
        let Ok(_held) = BUSY.try_lock() else { return false };
        let stop = || {
            while SEARCHES.load(Relaxed) > 0 && ON.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
            }
            !ON.load(Relaxed)
        };
        loop {
            let changed = CHANGED.swap(false, Relaxed);
            match keep(&dirs::cache(), &Walk::new(os::files::roots()), changed, &stop) {
                Ok(n) => new |= n,
                Err(_) => {
                    CHANGED.store(true, Relaxed);
                    break;
                }
            }
            if stop() || !CHANGED.load(Relaxed) {
                break;
            }
        }
    }
    if !ON.load(Relaxed) {
        clear();
    }
    new
}

/// Whether everything was read once, so that only little is left to do.
pub fn has_details() -> bool {
    !ON.load(Relaxed) || State::read(&dirs::cache()).checked > 0
}

/// When every file was looked at, and the places that were known, with when
/// they were last there.
#[derive(Default)]
struct State {
    checked: u64,
    places: Vec<(u64, String)>,
}

impl State {
    fn path(base: &Path) -> std::path::PathBuf {
        base.join(format!("{LIST}.at"))
    }

    fn read(base: &Path) -> State {
        let text = std::fs::read_to_string(State::path(base)).unwrap_or_default();
        let mut lines = text.lines();
        let checked = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
        State { checked, places: lines.filter_map(|l| l.split_once(' ')).filter_map(|(t, p)| Some((t.parse().ok()?, p.to_string()))).collect() }
    }

    fn write(&self, base: &Path) -> io::Result<()> {
        let places: String = self.places.iter().map(|(t, p)| format!("{t} {p}\n")).collect();
        dirs::write(&State::path(base), format!("{}\n{places}", self.checked).as_bytes())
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
    fn may(&mut self, name: &str) -> bool {
        let end = text::ending(name);
        if let Some(m) = self.0.get(end) {
            return *m;
        }
        let may = tags::may(&end.to_lowercase());
        self.0.insert(end.into(), may);
        may
    }

    /// A number for the files of a folder that may say something, or none when
    /// there are none. It is another one when the folder changed.
    fn count(&mut self, p: &Part) -> Option<u64> {
        let (mut all, mut any) = (0u64, false);
        for l in lines(p.names).filter(|l| !l.dir && !l.hidden) {
            if std::str::from_utf8(l.name).is_ok_and(|n| self.may(n)) {
                any = true;
                // They may come in any order.
                all = all.wrapping_add(quick(&[l.name]));
            }
        }
        any.then(|| quick(&[&all.to_le_bytes(), &p.time.to_le_bytes(), &VERSION.to_le_bytes()]).max(AGAIN + 1))
    }
}

type Folders = HashMap<u64, u64, BuildHasherDefault<Quick>>;

/// Bring the list to where the first one is. True when it is another one then.
fn keep(base: &Path, walk: &Walk, changed: bool, stop: &dyn Fn() -> bool) -> io::Result<bool> {
    let mut state = State::read(base);
    let full = time::now().checked_sub(state.checked).is_none_or(|t| t > HOUR);
    if !changed && !full {
        return Ok(false);
    }
    let path = list::path(base, LIST);
    if !path.is_file() {
        let _ = std::fs::remove_file(list::news_path(base, LIST));
        Out::new(base, LIST)?.finish(&path)?;
    }
    state.see(walk);
    let mut ends = Ends::default();
    // The folders that count, by a number instead of their path.
    let mut left = Folders::default();
    news::counted(base, OWN, |p| {
        if walk.tells(p.dir) != Tells::Far && let Some(n) = ends.count(&p) {
            left.insert(quick(&[p.dir.as_bytes()]), n);
        }
    })?;

    let mut pen = Pen { base, text: Vec::new(), last: Instant::now(), new: false, full: false };
    let mut done = Ok(true);
    let news = std::fs::read(list::news_path(base, LIST)).unwrap_or_default();
    let main = match List::open(&path) {
        Ok(l) => l,
        Err(e) => {
            // One that is broken is made anew the next time.
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
    };
    pen.full = main.is_full(base, LIST);
    news::each(&main, &news, &mut |p| {
        if !matches!(done, Ok(true)) {
            return;
        }
        match left.remove(&quick(&[p.dir.as_bytes()])) {
            None if state.is_away(walk, p.dir) => {}
            None => pen.put(&Part { sort: Sort::Gone, dir: p.dir, time: 0, names: b"" }, true),
            Some(n) if n == p.time && !full => {}
            Some(n) => done = pen.folder(p.dir, n, Some(&p), &mut ends, stop),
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
            if !pen.folder(&dir, n, None, &mut ends, stop)? {
                pen.save()?;
                return Ok(pen.new);
            }
        }
    }
    pen.save()?;
    if full {
        state.checked = time::now();
    }
    state.write(base)?;
    Ok(pen.new)
}

/// Writes down what is read, in steps.
struct Pen<'a> {
    base: &'a Path,
    text: Vec<u8>,
    last: Instant,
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
    fn folder(&mut self, dir: &str, time: u64, old: Option<&Part>, ends: &mut Ends, stop: &dyn Fn() -> bool) -> io::Result<bool> {
        let mut names = old.map_or(Vec::new(), |p| p.names.to_vec());
        loop {
            let (now, whole) = read(dir, &names, ends, &|| self.last.elapsed() > LONG || stop());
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
            names = now;
        }
        if self.text.len() > MUCH || self.last.elapsed() > LONG {
            self.save()?;
        }
        Ok(true)
    }

    fn save(&mut self) -> io::Result<()> {
        self.last = Instant::now();
        if self.text.is_empty() {
            return Ok(());
        }
        let path = list::news_path(self.base, LIST);
        let old = std::fs::read(&path).unwrap_or_default();
        let mut news = Vec::with_capacity(old.len() + self.text.len());
        let told = Told::by(&self.text);
        parts(&old).filter(|p| !told.has(p.dir)).for_each(|p| put(&mut news, &p));
        drop(told);
        news.append(&mut self.text);
        let main = list::path(self.base, LIST);
        // A large list is not to be written again and again as it grows.
        if news.len() <= news::SMALL.max(std::fs::metadata(&main)?.len() as usize / 4) {
            return dirs::write(&path, &news);
        }
        news::merge(self.base, LIST, &List::open(&main)?, &news, None)?;
        self.full = List::open(&main)?.is_full(self.base, LIST);
        Ok(())
    }
}

/// The lines for the files in a folder, taken from the old ones where nothing
/// changed. When told to stop, with those that are left of them, and false.
fn read(dir: &str, old: &[u8], ends: &mut Ends, stop: &dyn Fn() -> bool) -> (Vec<u8>, bool) {
    let mut had: HashMap<&[u8], &[u8]> = old.split(|c| *c == b'\n').filter_map(|l| Some((l.get(..STAMP)?, l))).collect();
    let (mut out, mut whole) = (Vec::with_capacity(old.len()), true);
    let base = dir.trim_end_matches('/');
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str().filter(|n| !n.contains('\n') && ends.may(n)) else { continue };
        if !e.file_type().is_ok_and(|t| t.is_file()) || os::files::hidden(&e, name) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let stamp = stamp(name, &m);
        if let Some(l) = had.remove(&stamp[..]) {
            out.extend(l);
            out.push(b'\n');
            continue;
        }
        if stop() {
            whole = false;
            break;
        }
        out.extend(stamp);
        // One that is somewhere else would be fetched, so it says nothing.
        if let Some((mut f, m)) = text::open(&format!("{base}/{name}")) {
            let t = tags::read(&mut f, m.len());
            if t.any() {
                put_tags(&mut out, name, &t);
            }
        }
        out.push(b'\n');
    }
    if !whole {
        had.into_values().for_each(|l| {
            out.extend(l);
            out.push(b'\n');
        });
    }
    (out, whole)
}

#[cfg(test)]
pub mod tests;
