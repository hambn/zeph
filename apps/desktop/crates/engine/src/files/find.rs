//! Searching the lists.
//!
//! The first list is looked through name by name, with room for slips of the
//! finger. The second one is twenty times as long, so it is searched for the
//! words as they are, which takes no longer.
//!
//! What fits is told in this order: names, then files in folders with such a
//! path, then what files say about themselves, and guesses last.

mod details;

use super::details::Searching;
use super::index::{self, OWN, REST};
use super::list::{self, Line, List, Part, Quick, Sort, Told, parts};
use super::{Hit, Item, helping, within};
use crate::kinds::Kind;
use crate::{dirs, os, search};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::hash::BuildHasherDefault;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};
use sys::seek::Word;

/// What a file has to be like besides its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub kind: Option<Kind>,
    /// Any of these endings.
    pub ends: Vec<String>,
    pub under: Option<String>,
    /// Changed within so many days.
    pub days: Option<u32>,
    pub over: Option<u64>,
    pub below: Option<u64>,
}

impl Want {
    pub fn any(&self) -> bool {
        *self != Want::default()
    }

    pub(super) fn name(&self, dir: bool, low: &str) -> bool {
        if self.kind.is_none() && self.ends.is_empty() {
            return true;
        }
        if dir {
            // ".ssh " was taken for a type, but can be a folder.
            return if self.ends.is_empty() { self.kind == Some(Kind::Folders) } else { self.kind.is_none() && self.ends.iter().any(|e| low.strip_prefix('.') == Some(e)) };
        }
        let end = low.rsplit_once('.').map_or("", |e| e.1);
        self.kind.is_none_or(|k| Kind::of(end) == Some(k)) && (self.ends.is_empty() || self.ends.iter().any(|e| e == end))
    }

    fn looks(&self) -> bool {
        self.days.is_some() || self.over.is_some() || self.below.is_some()
    }

    pub(super) fn facts(&self, m: &std::fs::Metadata, now: SystemTime) -> bool {
        let age = || m.modified().ok().and_then(|t| now.duration_since(t).ok()).unwrap_or_default().as_secs();
        self.days.is_none_or(|d| age() < d as u64 * 86400)
            && self.over.is_none_or(|n| m.is_file() && m.len() >= n)
            && self.below.is_none_or(|n| m.is_file() && m.len() < n)
    }
}

/// What is asked for.
pub struct Ask<'a> {
    pub text: &'a str,
    pub want: &'a Want,
    pub limit: usize,
    /// Only a few files are wanted among other things: hardly any from the
    /// second list, and no guesses there.
    pub brief: bool,
    /// What the user opened, and how much that counts, up to 1.
    pub used: &'a [(String, f32)],
    /// The search gives up when this moves past `mine`.
    pub turn: &'a AtomicU64,
    pub mine: u64,
}

/// What was found, the best first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// By their names, or by those of their folders.
    pub files: Vec<Item>,
    /// So many of these come before the details: the others are guesses, or
    /// hidden, or belong to programs.
    pub sure: usize,
    /// By what they say about themselves.
    pub details: Vec<Hit>,
}

/// How many files may be looked at for one search, which reads the disk.
const LOOKS: usize = 500_000;
/// A name with this score holds what was typed, or its words begin with it.
/// Below are guesses.
const FITS: f32 = 51.0;
/// From here on a word begins with it. Programs have so many files that the
/// middle of a word, as "kite" in "networkitem", says nothing there.
const BEGINS: f32 = 65.0;
/// How far hidden files and those of programs stay behind the user's own, and
/// guesses behind both.
const BEHIND: f32 = 50.0;
/// The very name that was typed is likely meant, wherever it is.
const EXACT_BEHIND: f32 = 25.0;
/// Files in a folder with such a path come after names that fit, however good
/// the folder is, and each folder below it is worth less.
const PLACED: f32 = 24.0;
/// So many of these folders are looked into, the best ones.
const FOLDERS: usize = 8;
/// How many threads search.
const THREADS: usize = 4;
/// What was found so far is shown when the rest takes longer than this.
const EARLY: Duration = Duration::from_millis(30);

/// Which characters are in a text, as bits. A text that lacks one of a word's
/// bits cannot hold that word, which is quicker to see than to search it.
const BITS: [u64; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let c = i as u8;
        t[i] = 1 << match c {
            b'a'..=b'z' => c - b'a',
            b'0'..=b'9' => 26 + c - b'0',
            _ => 36 + c % 28,
        };
        i += 1;
    }
    t
};

fn bits(s: &[u8]) -> u64 {
    s.iter().fold(0, |m, c| m | BITS[*c as usize])
}

struct Query<'a> {
    text: String,
    bits: u64,
    /// When there are several: each, to find in names and folders.
    words: Vec<(String, Word)>,
    /// They were put in quotes: only all of them, just so, count.
    exact: bool,
    /// The folder's path has to hold this.
    in_dir: Option<(String, Word)>,
    want: &'a Want,
    /// Nothing to look for, so what changed last comes first.
    newest: bool,
    /// Hidden files are asked for: by their name, or by the folder.
    hidden: bool,
    home: String,
    /// Folders with files that the user opened.
    warm: HashMap<&'a str, f32, BuildHasherDefault<Quick>>,
    now: SystemTime,
    looks: AtomicUsize,
    turn: &'a AtomicU64,
    mine: u64,
}

impl<'a> Query<'a> {
    fn new(a: &Ask<'a>) -> Query<'a> {
        Query::of(a, true)
    }

    /// `parts` is whether a slash is one between folders.
    fn of(a: &Ask<'a>, parts: bool) -> Query<'a> {
        let (typed, exact) = search::quoted(a.text);
        let q = search::fold(&dirs::ours(typed));
        // A slash asks for the folder as well: "music/live".
        let (in_dir, text) = match q.rsplit_once('/').filter(|_| parts) {
            Some((d, n)) => (Some(d.trim_start_matches('~').to_string()).filter(|d| !d.is_empty()), n.trim().to_string()),
            None => (None, q),
        };
        // A sign between words, as in "artist - title", may be missing there.
        let alone = |w: &str| w.chars().count() == 1 && !w.contains(char::is_alphanumeric);
        let text = if !exact && text.split(' ').any(alone) && text.contains(char::is_alphanumeric) { text.split(' ').filter(|w| !alone(w)).collect::<Vec<_>>().join(" ") } else { text };
        let mut words: Vec<(String, Word)> = text.split(' ').filter(|w| !w.is_empty()).take(16).map(|w| (w.into(), Word::new(w.as_bytes()))).collect();
        // The longest is the rarest.
        words.sort_by_key(|w| std::cmp::Reverse(w.0.len()));
        let mut warm: HashMap<&str, f32, _> = HashMap::default();
        for (p, much) in a.used {
            if let Some((dir, _)) = p.rsplit_once('/') {
                let w = warm.entry(dir).or_default();
                *w = w.max(*much);
            }
        }
        Query {
            bits: bits(text.replace(' ', "").as_bytes()),
            newest: text.is_empty() && in_dir.is_none(),
            hidden: text.starts_with('.') || a.want.under.as_deref().is_some_and(index::is_rest),
            exact,
            in_dir: in_dir.map(|d| (d.clone(), Word::new(d.as_bytes()))),
            home: dirs::text(&dirs::home()),
            now: SystemTime::now(),
            looks: AtomicUsize::new(0),
            want: a.want,
            turn: a.turn,
            mine: a.mine,
            words,
            warm,
            text,
        }
    }

    fn over(&self) -> bool {
        self.turn.load(Relaxed) != self.mine
    }

    /// Whether scoring this name could give anything.
    fn may(&self, name: &str, bits: u64) -> bool {
        let (q, n) = (self.text.as_bytes(), name.as_bytes());
        let starts = || n.iter().enumerate().any(|(i, c)| *c == q[0] && (i == 0 || !n[i - 1].is_ascii_alphanumeric()));
        match (self.bits & !bits).count_ones() {
            0 => q.contains(&b' ') || name.contains(&self.text) || starts(),
            // One slip of the finger.
            1 => q.len() > 4 && starts(),
            _ => false,
        }
    }

    fn score(&self, name: &str, bits: u64) -> Option<f32> {
        if self.text.is_empty() {
            return Some(FITS);
        }
        if !self.may(name, bits) {
            return None;
        }
        Some(search::score(&self.text, name)).filter(|s| *s >= 45.0 || (*s > 30.0 && self.text.len() > 4))
    }

    /// Whether a folder can hold it at all.
    fn enters(&self, dir: &str) -> bool {
        self.want.under.as_ref().is_none_or(|u| within(dir, u)) && self.in_dir.as_ref().is_none_or(|(d, w)| if dir.is_ascii() { w.is_in(dir.as_bytes()) } else { search::fold(dir).contains(d.as_str()) })
    }

    /// Which of several words begin one in the folder's path, as bits.
    fn placed(&self, dir: &str) -> u32 {
        if self.words.len() < 2 || self.exact { 0 } else { self.in_path(dir) }
    }

    fn in_path(&self, dir: &str) -> u32 {
        let dir = dir.strip_prefix(&self.home).unwrap_or(dir);
        let folded = if dir.is_ascii() { None } else { Some(search::fold(dir)) };
        let dir = folded.as_deref().unwrap_or(dir).as_bytes();
        self.words.iter().enumerate().filter(|(_, w)| begins(dir, &w.1).is_some_and(|b| b)).fold(0, |m, (i, _)| m | 1 << i)
    }

    /// "zeph readme" is a readme in a folder of that name.
    fn score_placed(&self, name: &str, placed: u32) -> Option<f32> {
        let (mut named, mut first) = (0, true);
        for (i, (_, w)) in self.words.iter().enumerate() {
            match begins(name.as_bytes(), w) {
                Some(b) => {
                    named += 1;
                    first &= b;
                }
                None if placed >> i & 1 == 1 => {}
                None => return None,
            }
        }
        // Of two alike, the one with less besides.
        let short = 1.0 - name.len().min(200) as f32 / 200.0;
        (named > 0).then(|| if first { BEGINS + 1.0 } else { FITS } + 6.0 * named as f32 / self.words.len() as f32 + short)
    }

    /// Where a score puts something, or whether it does not count there.
    fn rank(&self, s: f32, behind: bool) -> Option<f32> {
        match s {
            _ if self.text.is_empty() => Some(s),
            _ if !behind || self.hidden => Some(if s < FITS { s - BEHIND } else { s }),
            _ if s < FITS => None,
            _ if s >= 100.0 => Some(s - EXACT_BEHIND),
            _ => Some(s - if s < BEGINS { BEHIND * 2.0 } else { BEHIND }),
        }
    }

    /// What changed lately is more likely meant. With how many days ago that was.
    fn fresh(&self, m: &std::fs::Metadata) -> (f32, f32) {
        let days = m.modified().ok().and_then(|t| self.now.duration_since(t).ok()).map_or(0.0, |d| d.as_secs_f32() / 86400.0);
        (lately(days), days)
    }

    /// How many folders further down than one whose path has all the words
    /// this one is.
    fn below(&self, dir: &str) -> Option<usize> {
        let all = (1u32 << self.words.len()) - 1;
        if self.text.chars().count() < 3 || self.in_dir.is_some() || self.exact || self.in_path(dir) != all {
            return None;
        }
        let mut at = dir;
        let mut n = 0;
        while let Some((above, _)) = at.rsplit_once('/').filter(|a| self.in_path(a.0) == all) {
            (at, n) = (above, n + 1);
        }
        Some(n)
    }
}

fn lately(days: f32) -> f32 {
    6.0 / (1.0 + days / 7.0)
}

/// Whether a text holds a word, and if so whether one there begins with it.
fn begins(text: &[u8], w: &Word) -> Option<bool> {
    let (mut at, mut found) = (0, None);
    while let Some(i) = w.find(text, at) {
        if i == 0 || w.is_sign() || !text[i - 1].is_ascii_alphanumeric() {
            return Some(true);
        }
        found = Some(false);
        at = i + 1;
    }
    found
}

/// The best ones found so far.
struct Best<T> {
    all: Vec<(f32, T)>,
    keep: usize,
    /// What it takes to get in.
    floor: f32,
}

impl<T> Best<T> {
    fn new(keep: usize, floor: f32) -> Best<T> {
        Best { all: Vec::new(), keep, floor }
    }

    fn add(&mut self, s: f32, i: T) {
        self.all.push((s, i));
        if self.all.len() > self.keep * 2 {
            self.sort();
            self.floor = self.all.last().map_or(self.floor, |b| b.0);
        }
    }

    fn sort(&mut self) {
        self.all.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.all.truncate(self.keep);
    }
}

/// The best matches in the lists. `early` is handed what the first one gave
/// when the second takes long; it stays where it was in what comes then.
/// Without a name to look for, what changed last comes first.
pub fn find(a: &Ask, early: impl FnOnce(Found)) -> Found {
    find_in(&dirs::cache(), a, early)
}

pub fn find_in(base: &Path, a: &Ask, early: impl FnOnce(Found)) -> Found {
    let q = Query::new(a);
    if q.text.is_empty() && q.in_dir.is_none() && !a.want.any() {
        return Found::default();
    }
    let _first = Searching::begin();
    let begun = Instant::now();
    let used = opened(&q, a.used);
    let floor = |v: &[(f32, Item)]| if v.len() >= a.limit * 2 { v[a.limit * 2 - 1].0 } else { f32::MIN };
    let (mut own, folders) = pass(&q, &open(base, OWN), Look::Names, a.limit, f32::MIN, &mut || {});
    own.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sure = |o: &(f32, Item)| q.newest || o.0 > FITS - 20.0;
    // Not when there is no room for them.
    let placed = if own.iter().take_while(|o| sure(o)).count() < a.limit { placed(&q, folders, if a.brief { 3 } else { a.limit / 3 }) } else { Vec::new() };
    let mut details = details::look(&q, base, a.limit);
    if details.is_empty() && q.in_dir.is_some() {
        // "AC/DC" is no folder.
        details = details::look(&Query::of(a, false), base, a.limit);
    }
    if !details.is_empty() {
        // Then nobody has to guess.
        own.retain(sure);
    }

    let mut shown: Vec<Item> = Vec::new();
    let mut rest = Vec::new();
    // Those that programs change all the time are not what changed last.
    if !q.text.is_empty() || q.hidden || q.in_dir.is_some() {
        let lists = open(base, REST);
        let mut early = Some(early);
        let mut soon = || {
            if begun.elapsed() > EARLY && !q.over() && let Some(tell) = early.take() {
                shown = settle(&q, used.iter().chain(own.iter().filter(|o| sure(o))).chain(&placed).cloned().collect(), a.limit);
                tell(Found { files: shown.clone(), sure: shown.len(), details: details.clone() });
            }
        };
        rest = pass(&q, &lists, Look::Words, a.limit, floor(&own), &mut soon).0;
        if details.is_empty() && used.len() + own.len() + placed.len() + rest.len() < 5 && !a.brief && !q.exact && q.text.len() > 4 {
            rest = pass(&q, &lists, Look::Guesses, a.limit, f32::MIN, &mut soon).0;
        }
    }
    if q.over() {
        return Found::default();
    }
    if a.brief {
        rest.retain(|r| r.0 > 0.0);
        rest.sort_by(|a, b| b.0.total_cmp(&a.0));
        rest.truncate(3);
    }
    // Behind the folders, which behind names that fit.
    let late = own.iter().filter(|o| !sure(o)).chain(rest.iter().filter(|r| r.0 < PLACED * 2.0)).map(|i| &i.1.path);
    let late: HashSet<String> = late.filter(|p| !used.iter().any(|u| u.1.path == **p)).cloned().collect();
    let all = settle(&q, used.into_iter().chain(own).chain(placed).chain(rest).collect(), a.limit + shown.len());
    let (late, first): (Vec<Item>, Vec<Item>) = all.into_iter().filter(|i| !shown.contains(i)).partition(|i| late.contains(&i.path));
    shown.extend(first);
    let sure = shown.len().min(a.limit);
    shown.extend(late);
    shown.truncate(a.limit);
    Found { files: shown, sure, details }
}

/// What changed last in the best of the folders whose path has the words.
fn placed(q: &Query, mut folders: Vec<(f32, String)>, limit: usize) -> Vec<(f32, Item)> {
    folders.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(f32, Item)> = Vec::new();
    for (s, dir) in folders.into_iter().take(FOLDERS) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten().take(2000) {
            let name = e.file_name();
            let Some(name) = name.to_str().filter(|n| !os::files::hidden(&e, n)) else { continue };
            // Folders in it are found by their own names, or not meant.
            let Ok(m) = e.metadata() else { continue };
            if m.is_file() && q.want.name(false, &search::fold(name)) && q.want.facts(&m, q.now) {
                out.push((s + q.fresh(&m).0, item(&dir, name, false)));
            }
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(limit);
    out
}

/// The best of these that are still there.
fn settle(q: &Query, mut v: Vec<(f32, Item)>, limit: usize) -> Vec<Item> {
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut had = HashSet::new();
    let there = |(s, i): (f32, Item)| {
        if os::files::asleep(&i.path) {
            return Some((s, i));
        }
        let m = std::fs::symlink_metadata(&i.path).ok()?;
        Some((if q.newest { s } else { s + q.fresh(&m).0 }, i))
    };
    // A few more than asked for, as fresh ones move up.
    let mut v: Vec<(f32, Item)> = v.into_iter().filter(|i| had.insert(i.1.path.clone())).filter_map(there).take(limit * 2).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(limit).map(|b| b.1).collect()
}

/// What the user opened before, which needs no list.
fn opened(q: &Query, used: &[(String, f32)]) -> Vec<(f32, Item)> {
    if q.text.is_empty() {
        return Vec::new();
    }
    let one = |(path, much): &(String, f32)| {
        let (dir, name) = path.trim_end_matches('/').rsplit_once('/')?;
        let low = search::fold(name);
        if q.exact && !low.contains(&q.text) {
            return None;
        }
        let s = q.score(&low, bits(low.as_bytes())).filter(|s| *s >= FITS).or_else(|| q.score_placed(&low, q.placed(dir)).filter(|_| q.words.len() > 1))?;
        if !q.enters(dir) || os::files::asleep(path) {
            return None;
        }
        let m = std::fs::metadata(path).ok()?;
        let fits = q.want.name(m.is_dir(), &low) && (!q.want.looks() || q.want.facts(&m, q.now));
        fits.then(|| (s + 25.0 * much, Item::new(path.clone(), m.is_dir())))
    };
    used.iter().filter_map(one).collect()
}

/// A list and its news.
pub struct Open {
    pub list: List,
    pub news: Vec<u8>,
    rest: bool,
}

/// Those for one of the two that are there. Others may have files here as well.
pub fn open(base: &Path, list: &str) -> Vec<Open> {
    let more = os::files::more_lists(base, list);
    let one = |name: &str| {
        // The news first: when both are being made one, nothing is missed.
        let news = std::fs::read(list::news_path(base, name)).unwrap_or_default();
        Some(Open { list: List::open(&list::path(base, name)).ok()?, news, rest: list == REST })
    };
    std::iter::once(list.to_string()).chain(more).filter_map(|n| one(&n)).collect()
}

/// How a list is looked through.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// Name by name.
    Names,
    /// Only for names with the words in them.
    Words,
    /// Name by name, for what is not quite what was typed.
    Guesses,
}

/// Go through every part of some lists on several threads, each with what it
/// has to `make`, and get that back. This thread calls `soon` now and then.
fn across<S: Send>(q: &Query, lists: &[Open], make: impl Fn() -> S + Sync, part: impl Fn(&mut S, &Part, bool) + Sync, soon: &mut dyn FnMut()) -> Vec<S> {
    let told: Vec<Told> = lists.iter().map(|l| Told::by(&l.news)).collect();
    // The last one of each list is its news.
    let jobs: Vec<(usize, usize)> = lists.iter().enumerate().flat_map(|(i, l)| (0..=l.list.blocks()).map(move |b| (i, b))).collect();
    let (at, all) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let work = |soon: &mut dyn FnMut()| {
        let mut s = make();
        let mut room = list::Room::default();
        while let Some((l, b)) = jobs.get(at.fetch_add(1, Relaxed)).filter(|_| !q.over()) {
            let (open, told) = (&lists[*l], &told[*l]);
            if *b == open.list.blocks() {
                parts(&open.news).filter(|p| p.sort != Sort::Gone).for_each(|p| part(&mut s, &p, open.rest));
            } else if let Ok(block) = open.list.read(*b, &mut room) {
                parts(block).filter(|p| !told.has(p.dir)).for_each(|p| part(&mut s, &p, open.rest));
            }
            soon();
        }
        all.lock().unwrap().push(s);
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(THREADS).min(jobs.len() / 2);
    std::thread::scope(|s| {
        for _ in 1..threads {
            let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn_scoped(s, || helping(|| work(&mut || {})));
        }
        work(soon);
    });
    all.into_inner().unwrap()
}

/// Look for names. What does not reach `floor` is left out. Gives the folders
/// as well whose path has all the words.
fn pass(q: &Query, lists: &[Open], look: Look, limit: usize, floor: f32, soon: &mut dyn FnMut()) -> (Vec<(f32, Item)>, Vec<(f32, String)>) {
    let make = || Scan { q, look, rest: false, low: Vec::with_capacity(1024), best: Best::new(limit * 2, floor), folders: Best::new(FOLDERS, f32::MIN) };
    let part = |s: &mut Scan, p: &Part, rest| {
        s.rest = rest;
        s.part(p);
    };
    let (mut all, mut folders) = (Vec::new(), Vec::new());
    for mut s in across(q, lists, make, part, soon) {
        all.append(&mut s.best.all);
        folders.append(&mut s.folders.all);
    }
    (all, folders)
}

/// One thread's way through a list.
struct Scan<'a> {
    q: &'a Query<'a>,
    look: Look,
    rest: bool,
    /// Room to work in.
    low: Vec<u8>,
    best: Best<Item>,
    folders: Best<String>,
}

impl Scan<'_> {
    fn part(&mut self, p: &Part) {
        let q = self.q;
        if !q.enters(p.dir) {
            return;
        }
        // Close to home and folders come before deep files.
        let deep = p.dir.trim_end_matches('/').matches('/').count() as f32 * 0.8 - q.warm.get(p.dir).map_or(0.0, |w| w * 5.0);
        let placed = q.placed(p.dir);
        if self.look == Look::Names && !q.text.is_empty() && !os::files::asleep(p.dir) && let Some(n) = q.below(p.dir) {
            let days = q.now.duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_nanos() as f32 / 86400e9) - p.time as f32 / 86400e9;
            let s = PLACED - n as f32 * 2.0 - deep + lately(if p.time > list::AGAIN { days.max(0.0) } else { 365.0 });
            if s > self.folders.floor {
                self.folders.add(s, p.dir.into());
            }
        }
        // Those whose age or size counts too.
        let mut looks: Vec<(f32, &str, bool)> = Vec::new();
        if self.look == Look::Words && !q.text.is_empty() {
            self.words(p, deep, placed, &mut looks);
        } else {
            self.names(p, deep, placed, &mut looks);
        }
        self.looks(p, looks);
    }

    fn names<'p>(&mut self, p: &Part<'p>, deep: f32, placed: u32, looks: &mut Vec<(f32, &'p str, bool)>) {
        let q = self.q;
        let mut rest = p.names;
        while rest.len() > 2 {
            let start = rest;
            self.low.clear();
            let (mut has, mut all) = (0, 0);
            for c in rest[2..].iter().take_while(|c| **c != b'\n') {
                let c = c.to_ascii_lowercase();
                self.low.push(c);
                has |= BITS[c as usize];
                all |= c;
            }
            let line = &start[..2 + self.low.len()];
            rest = rest.get(line.len() + 1..).unwrap_or(&[]);
            // Most names end here.
            if all < 128 && placed == 0 && (q.bits & !has).count_ones() > 1 {
                continue;
            }
            let Some(l) = Line::of(line) else { continue };
            if let Some(plain) = l.plain {
                self.low.clear();
                self.low.extend(plain);
                has = bits(plain);
            }
            self.line(p, &l, has, deep, placed, looks);
        }
    }

    fn words<'p>(&mut self, p: &Part<'p>, deep: f32, placed: u32, looks: &mut Vec<(f32, &'p str, bool)>) {
        let q = self.q;
        // One that is not in the path has to be in the name.
        let missing = (0..q.words.len()).find(|i| placed >> i & 1 == 0);
        let tries = missing.map_or(0..q.words.len(), |i| i..i + 1);
        // Only the very name can still get in when there are enough others.
        let full = self.best.floor >= 100.0 - BEHIND - deep && !q.hidden && q.words.len() == 1;
        for i in tries {
            let mut at = 0;
            while let Some(hit) = q.words[i].1.find(p.names, at) {
                let start = p.names[..hit].iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
                if hit < start + 2 {
                    at = start + 2;
                    continue;
                }
                let end = p.names[hit..].iter().position(|c| *c == b'\n').map_or(p.names.len(), |i| hit + i);
                at = end;
                if full && end - start - 2 != q.text.len() && p.names[start..end].is_ascii() {
                    continue;
                }
                let Some(l) = Line::of(&p.names[start..end]) else { continue };
                self.low.clear();
                self.low.extend(l.plain.unwrap_or(l.name).iter().map(u8::to_ascii_lowercase));
                let has = bits(&self.low);
                self.line(p, &l, has, deep, placed, looks);
            }
        }
    }

    /// One name, whose plain form is in `low`.
    fn line<'p>(&mut self, p: &Part<'p>, l: &Line<'p>, has: u64, deep: f32, placed: u32, looks: &mut Vec<(f32, &'p str, bool)>) {
        let q = self.q;
        let (Ok(name), Ok(low)) = (std::str::from_utf8(l.name), std::str::from_utf8(&self.low)) else { return };
        if q.exact && !low.contains(&q.text) {
            return;
        }
        if !q.want.name(l.dir, low) || (q.text.is_empty() && l.hidden && !q.hidden) {
            return;
        }
        let behind = self.rest || l.hidden;
        let mut s = q.score(low, has);
        if q.words.len() > 1 && s.is_none_or(|s| s < BEGINS) {
            s = q.score_placed(low, placed).filter(|p| s.is_none_or(|s| *p > s)).or(s);
        }
        let s = match s {
            Some(s) if self.look == Look::Guesses => Some(s - BEHIND * 2.5),
            Some(s) => q.rank(s, behind),
            None => None,
        };
        let Some(s) = s.map(|s| s + if l.dir { 2.0 } else { 0.0 } - deep) else { return };
        if s <= self.best.floor && !q.newest {
            return;
        }
        if q.newest || q.want.looks() {
            looks.push((s, name, l.dir));
        } else {
            self.best.add(s, item(p.dir, name, l.dir));
        }
    }

    fn looks(&mut self, p: &Part, looks: Vec<(f32, &str, bool)>) {
        let q = self.q;
        if looks.is_empty() || q.over() || os::files::asleep(p.dir) || q.looks.fetch_add(looks.len(), Relaxed) > LOOKS {
            return;
        }
        // Windows is slow to ask about one file, but tells all of a folder at once.
        let all: HashMap<_, _> = if cfg!(windows) && looks.len() > 2 { std::fs::read_dir(p.dir).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name(), e.metadata().ok()?))).collect() } else { HashMap::new() };
        for (s, name, is_dir) in looks {
            let i = item(p.dir, name, is_dir);
            let m = all.get(OsStr::new(name)).cloned().or_else(|| std::fs::symlink_metadata(&i.path).ok());
            let Some(m) = m.filter(|m| q.want.facts(m, q.now)) else { continue };
            let s = if q.newest { 100_000.0 - q.fresh(&m).1 } else { s };
            if s > self.best.floor {
                self.best.add(s, i);
            }
        }
    }
}

fn item(dir: &str, name: &str, is_dir: bool) -> Item {
    Item { path: format!("{}/{name}", dir.trim_end_matches('/')), name: name.into(), dir: is_dir }
}

#[cfg(test)]
mod tests {
    use super::super::index::Tells;
    use super::super::scene::Scene;
    use super::*;

    fn scene(name: &str, files: &[&str]) -> Scene {
        let s = Scene::new(name, Tells::Time);
        files.iter().for_each(|f| s.file(f));
        s.list();
        s
    }

    #[test]
    fn names_are_found() {
        let long = format!("{0}/{0}/{0}/a far away treasure.txt", "a folder with quite a long name so that the path gets longer than Windows likes".repeat(2));
        let s = scene("names", &["Work/Kite Report 2024.pdf", "Work/kite.txt", "Fun/my kites/x.png", "Fun/Čajovna Résumé.docx", "Fun/письмо другу.txt", "Fun/報告書.pdf", &long]);
        // At the end what is in a folder with that name.
        assert_eq!(s.find("kite"), ["Work/kite.txt", "Work/Kite Report 2024.pdf", "Fun/my kites", "Fun/my kites/x.png"]);
        assert_eq!(s.find("2024 report"), ["Work/Kite Report 2024.pdf"]);
        assert_eq!(s.find("reprot 2024"), Vec::<String>::new());
        assert_eq!(s.find("resume"), ["Fun/Čajovna Résumé.docx"]);
        assert_eq!(s.find("ДРУГУ"), ["Fun/письмо другу.txt"]);
        assert_eq!(s.find("報告"), ["Fun/報告書.pdf"]);
        assert_eq!(s.find("treasure"), [long.as_str()]);
        assert_eq!(s.find("work/kite").len(), 2);
        assert_eq!(s.find("zebra").len(), 0);
        // A word may be that of a folder.
        assert_eq!(s.find("work kite"), ["Work/kite.txt", "Work/Kite Report 2024.pdf"]);
        assert_eq!(s.find("kites png").len(), 1);
        assert_eq!(s.find("fun zebra").len(), 0);
        // Narrowed down.
        let under = |p: String| Want { under: Some(p), ..Default::default() };
        assert_eq!(s.find_with("kite", under(s.at("Fun")), &[]), ["Fun/my kites", "Fun/my kites/x.png"]);
        assert_eq!(s.find_with("kite", under(s.at("Wor")), &[]).len(), 0);
        assert_eq!(s.find_with("kite", under(String::new()), &[]).len(), 4, "everywhere");
        assert_eq!(s.find_with("kite", Want { ends: vec!["pdf".into()], days: Some(1), below: Some(6), ..Default::default() }, &[]), ["Work/Kite Report 2024.pdf"]);
        assert_eq!(s.find_with("kite", Want { over: Some(6), ..Default::default() }, &[]).len(), 0);
        #[cfg(windows)]
        assert_eq!(s.find_with("kite", under(s.at("fun").to_uppercase()), &[]), ["Fun/my kites", "Fun/my kites/x.png"]);
        // Just so.
        assert_eq!(s.find("\"kite report\""), ["Work/Kite Report 2024.pdf"]);
        assert_eq!(s.find("\"report kite\"").len(), 0);
    }

    /// A path leads to what is in it, the nearest first, but not into folders
    /// of programs.
    #[test]
    fn paths_are_found() {
        let s = scene("paths", &["Trips/Rome 2023/a.jpg", "Trips/Rome 2023/food/b.jpg", "Trips/Rome 2023/.c.jpg", "Trips/Paris/d.jpg", "Rome.txt", "Rome/node_modules/e.jpg", "Work/trip.txt"]);
        assert_eq!(s.find("trips rome"), ["Trips/Rome 2023", "Trips/Rome 2023/a.jpg", "Trips/Rome 2023/food/b.jpg"]);
        let v = s.find("rome");
        assert_eq!(v[..3], ["Rome", "Trips/Rome 2023", "Rome.txt"]);
        assert!(v.contains(&"Trips/Rome 2023/a.jpg".into()) && !v.contains(&"Rome/node_modules/e.jpg".into()), "{v:?}");
        let ends = Want { ends: vec!["jpg".into()], ..Default::default() };
        let v = s.find_with("trips", ends, &[]);
        assert_eq!((v.len(), v[2].as_str()), (3, "Trips/Rome 2023/food/b.jpg"));
    }

    /// Hidden files and those of programs are found after the user's own, and
    /// guesses after both.
    #[test]
    fn everything_is_found_in_order() {
        let s = scene("order", &["Work/my gadget.txt", "Work/gadgte.txt", ".config/gadget.conf", ".gadgetrc", "app/node_modules/gadget/index.js", "app/node_modules/x/widgadgets.js", "app/.git/objects/gadget"]);
        assert_eq!(s.find("gadget"), ["Work/my gadget.txt", "app/node_modules/gadget", ".config/gadget.conf", ".gadgetrc", "Work/gadgte.txt", "app/node_modules/x/widgadgets.js"]);
        // With its dot, it is asked for.
        assert_eq!(s.find(".gadget")[0], ".gadgetrc");
        assert_eq!(s.find(".config"), [".config"]);
        let under = |p: &str| Want { under: Some(s.at(p)), ..Default::default() };
        assert_eq!(s.find_with("gadget", under(".config"), &[]), [".config/gadget.conf"]);
        assert_eq!(s.find_with("", Want { ends: vec!["conf".into()], ..Default::default() }, &[]).len(), 0, "programs change all the time");
        assert_eq!(s.find_with("", Want { ends: vec!["conf".into()], ..under(".config") }, &[]), [".config/gadget.conf"]);
        // Two words, one of them a hidden folder's.
        assert_eq!(s.find("config gadget"), [".config/gadget.conf"]);
        // A slip of the finger, when there is hardly anything else.
        assert!(s.find("gadgetcr").is_empty() && s.find("gadgetrx").is_empty());
        assert_eq!(s.find("widgagdets"), ["app/node_modules/x/widgadgets.js"]);
        // What is opened often comes first, wherever it is.
        let used = [(s.at(".config/gadget.conf"), 1.0), (s.at("gone gadget"), 1.0)];
        assert_eq!(s.find_with("gadget", Want::default(), &used)[..2], [".config/gadget.conf", "Work/my gadget.txt"]);
    }

    /// What is shown early stays where it is.
    #[test]
    fn early_ones_stay() {
        let s = scene("early", &["a kite.txt", ".kite", ".x/kite"]);
        let q = Ask { text: "kite", want: &Want::default(), limit: 2, brief: false, used: &[], turn: &AtomicU64::new(1), mine: 1 };
        let all = find_in(&s.base, &q, |_| {});
        assert_eq!(all.files.len(), 2);
        assert_eq!(all.files[0].name, "a kite.txt");
        assert_eq!(find_in(&s.base, &Ask { mine: 2, ..q }, |_| panic!("over")), Found::default());
    }

    /// Skipping a name early must not lose one that would have been found.
    #[test]
    fn the_quick_look_loses_nothing() {
        let names = ["Visual Studio Code", "Firefox", "my-notes_2024.txt", "HolidayPhoto (3).jpg", "Budget.final.v2.xlsx", "über uns.md", "_config.yml", "x"];
        let queries = ["vsc", "firefxo", "frefox", "fierfox", "note", "notes 2024", "photo", "hp3", "bfv", "uber", "config", "confog", "studoi", "x", "final budget", "2024"];
        let (want, turn) = (Want::default(), AtomicU64::new(1));
        let mut hits = 0;
        for q in queries {
            let query = Query::new(&Ask { text: q, want: &want, limit: 1, brief: false, used: &[], turn: &turn, mine: 1 });
            for n in names.map(search::fold) {
                let s = Some(search::score(q, &n)).filter(|s| *s >= 45.0 || (*s > 30.0 && q.len() > 4));
                assert_eq!(query.score(&n, bits(n.as_bytes())), s, "{q} in {n}");
                hits += s.is_some() as usize;
            }
        }
        assert!(hits > 15);
    }

    /// How long it takes with the files of this computer: `ZEPH_LISTS` names
    /// a folder for the lists.
    #[test]
    #[ignore]
    fn measure() {
        let base = std::path::PathBuf::from(std::env::var("ZEPH_LISTS").unwrap());
        std::fs::create_dir_all(&base).unwrap();
        let begun = Instant::now();
        if !list::path(&base, REST).is_file() {
            index::write(&base, os::files::roots(), || eprintln!("own list {:?}", begun.elapsed())).unwrap();
            eprintln!("both lists {:?}", begun.elapsed());
        }
        for q in std::env::var("ZEPH_FIND").unwrap_or("kite,readme,.zshrc,config.toml,a report,xq,project notes,libstdc".into()).split(',') {
            let mut took = Vec::new();
            let mut all = Found::default();
            for _ in 0..15 {
                let t = Instant::now();
                let ask = Ask { text: q, want: &Want::default(), limit: 60, brief: false, used: &[], turn: &AtomicU64::new(1), mine: 1 };
                all = find_in(&base, &ask, |v| eprintln!("  early {} after {:?}", v.files.len(), t.elapsed()));
                took.push(t.elapsed());
            }
            took.sort();
            eprintln!("{q}: {} and {} in {:?} ({:?})", all.files.len(), all.details.len(), took[7], took[0]);
            all.files.iter().take(6).for_each(|i| eprintln!("    {}", i.path));
            all.details.iter().take(6).for_each(|h| eprintln!("    {}: {}", h.item.path, h.line));
        }
    }
}
