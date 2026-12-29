//! Searching the index.

use super::index::{self, Part, parts};
use super::news::{self, Skips};
use super::{Item, within};
use crate::kinds::Kind;
use crate::{dirs, os, search};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::SystemTime;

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

    fn name(&self, dir: bool, low: &str) -> bool {
        if self.kind.is_none() && self.ends.is_empty() {
            return true;
        }
        if dir {
            return self.kind == Some(Kind::Folders) && self.ends.is_empty();
        }
        let end = low.rsplit_once('.').map_or("", |e| e.1);
        self.kind.is_none_or(|k| Kind::of(end) == Some(k)) && (self.ends.is_empty() || self.ends.iter().any(|e| e == end))
    }

    fn looks(&self) -> bool {
        self.days.is_some() || self.over.is_some() || self.below.is_some()
    }

    fn facts(&self, m: &std::fs::Metadata, now: SystemTime) -> bool {
        let age = || m.modified().ok().and_then(|t| now.duration_since(t).ok()).unwrap_or_default().as_secs();
        self.days.is_none_or(|d| age() < d as u64 * 86400)
            && self.over.is_none_or(|n| m.is_file() && m.len() >= n)
            && self.below.is_none_or(|n| m.is_file() && m.len() < n)
    }
}

/// How many files may be looked at for one search, which reads the disk.
const LOOKS: usize = 500_000;
/// A name with this score holds what was typed, or its words begin with it.
/// Below are guesses.
const FITS: f32 = 51.0;
/// From here on a word begins with it. Programs have so many files that the
/// middle of a word, as "kite" in "networkitem", says nothing there.
const BEGINS: f32 = 65.0;
/// How far what belongs to programs stays behind the user's own files, and
/// guesses behind both.
const BEHIND: f32 = 50.0;
/// Folders that one thread takes at a time, and how many threads there are.
const AT_ONCE: usize = 256;
const THREADS: usize = 4;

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
    want: &'a Want,
    /// Nothing to look for, so what changed last comes first.
    newest: bool,
    now: SystemTime,
    looks: AtomicUsize,
    turn: &'a AtomicU64,
    mine: u64,
}

impl Query<'_> {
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
            return Some(50.0);
        }
        if !self.may(name, bits) {
            return None;
        }
        Some(search::score(&self.text, name)).filter(|s| *s >= 45.0 || (*s > 30.0 && self.text.len() > 4))
    }

    /// What changed lately is more likely meant. With how many days ago that was.
    fn fresh(&self, m: &std::fs::Metadata) -> (f32, f32) {
        let days = m.modified().ok().and_then(|t| self.now.duration_since(t).ok()).map_or(0.0, |d| d.as_secs_f32() / 86400.0);
        (6.0 / (1.0 + days / 7.0), days)
    }
}

/// The best ones found so far.
struct Best {
    all: Vec<(f32, Item)>,
    keep: usize,
    /// What it takes to get in.
    floor: f32,
}

impl Best {
    fn add(&mut self, s: f32, i: Item) {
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

/// The best matches in the index. Gives up when `turn` moves past `mine`.
/// Without a name to look for, what changed last comes first.
pub fn find(q: &str, want: &Want, limit: usize, turn: &AtomicU64, mine: u64) -> Vec<Item> {
    find_in(&dirs::cache(), q, want, limit, turn, mine)
}

pub fn find_in(base: &Path, q: &str, want: &Want, limit: usize, turn: &AtomicU64, mine: u64) -> Vec<Item> {
    let q = search::fold(&dirs::ours(q.trim()));
    if q.is_empty() && !want.any() {
        return Vec::new();
    }
    // The small one first: when both are being made one, nothing is missed.
    let small = std::fs::read(news::path(base)).unwrap_or_default();
    let Ok(main) = sys::Map::file(&index::path(base)) else { return Vec::new() };
    // A slash asks for the folder as well: "music/live".
    let (in_dir, q) = match q.rsplit_once('/') {
        Some((d, n)) => (Some(d.trim_start_matches('~').to_string()), n.to_string()),
        None => (None, q),
    };
    let newest = q.is_empty() && in_dir.is_none();
    let q = Query { bits: bits(q.replace(' ', "").as_bytes()), text: q, want, newest, now: SystemTime::now(), looks: AtomicUsize::new(0), turn, mine };
    let mut skips = Skips::new(&small);
    let there = |p: &Part| in_dir.as_ref().is_none_or(|d| search::fold(p.dir).contains(d.as_str())) && want.under.as_ref().is_none_or(|u| within(p.dir, u));
    let folders: Vec<Part> = parts(&small).filter(|p| !p.gone).chain(parts(&main).filter(|p| !skips.has(p.dir))).filter(there).collect();

    let at = AtomicUsize::new(0);
    let work = || {
        let mut best = Best { all: Vec::new(), keep: limit * 2, floor: f32::MIN };
        let mut low = Vec::with_capacity(1024);
        while let Some(some) = folders.get(at.fetch_add(AT_ONCE, Relaxed)..).filter(|f| !f.is_empty() && !q.over()) {
            some.iter().take(AT_ONCE).for_each(|p| search_part(&q, p, &mut low, &mut best));
        }
        best.all
    };
    let mut best = Best { all: Vec::new(), keep: usize::MAX / 2, floor: f32::MIN };
    let threads = if folders.len() < AT_ONCE * 4 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(THREADS) };
    std::thread::scope(|s| {
        let others: Vec<_> = (1..threads).filter_map(|_| std::thread::Builder::new().stack_size(256 * 1024).spawn_scoped(s, work).ok()).collect();
        best.all = work();
        others.into_iter().for_each(|t| best.all.extend(t.join().unwrap_or_default()));
    });
    if q.over() {
        return Vec::new();
    }
    best.sort();
    // Some may be gone since. A few more than asked for, as fresh ones move up.
    let mut found: Vec<(f32, Item)> = best.all.into_iter().filter_map(|(s, i)| std::fs::metadata(&i.path).ok().map(|m| (if newest { s } else { s + q.fresh(&m).0 }, i))).take(limit * 2).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(limit);
    found.into_iter().map(|b| b.1).collect()
}

/// Look through one folder. `low` is room to work in.
fn search_part(q: &Query, p: &Part, low: &mut Vec<u8>, best: &mut Best) {
    let behind = os::files::programs(p.dir) && !q.want.under.as_ref().is_some_and(|u| os::files::programs(u));
    if behind && q.text.is_empty() {
        return;
    }
    // Close to home and folders come before deep files.
    let deep = p.dir.trim_end_matches('/').matches('/').count() as f32 * 0.8 + if behind { BEHIND } else { 0.0 };
    let item = |name: &str, dir: bool| Item { path: format!("{}/{name}", p.dir.trim_end_matches('/')), name: name.into(), dir };
    // Those whose age or size counts too.
    let mut look: Vec<(f32, &str, bool)> = Vec::new();
    let mut rest = p.names;
    while rest.len() > 2 {
        let is_dir = rest[0] == b'd';
        low.clear();
        let (mut has, mut all) = (0, 0);
        for c in rest[2..].iter().take_while(|c| **c != b'\n') {
            let c = c.to_ascii_lowercase();
            low.push(c);
            has |= BITS[c as usize];
            all |= c;
        }
        let name = &rest[2..2 + low.len()];
        rest = rest.get(name.len() + 3..).unwrap_or(&[]);
        // Most names end here.
        if all < 128 && (q.bits & !has).count_ones() > 1 {
            continue;
        }
        let Ok(name) = std::str::from_utf8(name) else { continue };
        if all >= 128 {
            *low = search::fold(name).into_bytes();
            has = bits(low);
        }
        let Ok(low) = std::str::from_utf8(low) else { continue };
        if !q.want.name(is_dir, low) {
            continue;
        }
        let Some(mut s) = q.score(low, has).filter(|s| !behind || *s >= FITS) else { continue };
        s += if is_dir { 2.0 } else { 0.0 } - if s < if behind { BEGINS } else { FITS } && !q.text.is_empty() { BEHIND } else { 0.0 } - deep;
        if s <= best.floor && !q.newest {
            continue;
        }
        if q.newest || q.want.looks() {
            look.push((s, name, is_dir));
        } else {
            best.add(s, item(name, is_dir));
        }
    }
    if look.is_empty() || q.over() || q.looks.fetch_add(look.len(), Relaxed) > LOOKS {
        return;
    }
    // Windows is slow to ask about one file, but tells all of a folder at once.
    let all: HashMap<_, _> = if cfg!(windows) && look.len() > 2 { std::fs::read_dir(p.dir).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name(), e.metadata().ok()?))).collect() } else { HashMap::new() };
    for (s, name, is_dir) in look {
        let i = item(name, is_dir);
        let m = all.get(OsStr::new(name)).cloned().or_else(|| std::fs::symlink_metadata(&i.path).ok());
        let Some(m) = m.filter(|m| q.want.facts(m, q.now)) else { continue };
        let s = if q.newest { 100_000.0 - q.fresh(&m).1 } else { s };
        if s > best.floor {
            best.add(s, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Lists some files below a folder of its own and hands both over.
    fn with(name: &str, files: &[&str], check: impl Fn(&str, &dyn Fn(&str, Want) -> Vec<String>)) {
        let top = std::env::temp_dir().join(format!("zeph-find-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        let home = dirs::text(&top.join("home"));
        fs::create_dir_all(top.join("lists")).unwrap();
        for f in files {
            let p = format!("{home}/{f}");
            fs::create_dir_all(dirs::above(&p)).unwrap();
            fs::write(p, "12345").unwrap();
        }
        index::write(&top.join("lists"), vec![home.clone()]).unwrap();
        check(&home, &|q, want| find_in(&top.join("lists"), q, &want, 60, &AtomicU64::new(1), 1).into_iter().map(|i| i.path[home.len() + 1..].to_string()).collect());
        fs::remove_dir_all(top).unwrap();
    }

    #[test]
    fn names_are_found() {
        let long = format!("{0}/{0}/{0}/a far away treasure.txt", "a folder with quite a long name so that the path gets longer than Windows likes".repeat(2));
        let all = ["Work/Kite Report 2024.pdf", "Work/kite.txt", "Fun/my kites/x.png", "Fun/Čajovna Résumé.docx", "Fun/письмо другу.txt", "Fun/報告書.pdf", &long];
        with("names", &all, |home, find| {
            assert_eq!(find("kite", Want::default()), ["Work/kite.txt", "Work/Kite Report 2024.pdf", "Fun/my kites"]);
            assert_eq!(find("2024 report", Want::default()), ["Work/Kite Report 2024.pdf"]);
            assert_eq!(find("reprot 2024", Want::default()), Vec::<String>::new());
            assert_eq!(find("resume", Want::default()), ["Fun/Čajovna Résumé.docx"]);
            assert_eq!(find("ДРУГУ", Want::default()), ["Fun/письмо другу.txt"]);
            assert_eq!(find("報告", Want::default()), ["Fun/報告書.pdf"]);
            assert_eq!(find("treasure", Want::default()), [long.as_str()]);
            assert_eq!(find("work/kite", Want::default()).len(), 2);
            assert_eq!(find("zebra", Want::default()).len(), 0);
            // Narrowed down.
            let under = |p: String| Want { under: Some(p), ..Default::default() };
            assert_eq!(find("kite", under(format!("{home}/Fun"))), ["Fun/my kites"]);
            assert_eq!(find("kite", under(format!("{home}/Wor"))).len(), 0);
            assert_eq!(find("kite", under(String::new())).len(), 3, "everywhere");
            assert_eq!(find("kite", Want { ends: vec!["pdf".into()], days: Some(1), below: Some(6), ..Default::default() }), ["Work/Kite Report 2024.pdf"]);
            assert_eq!(find("kite", Want { over: Some(6), ..Default::default() }).len(), 0);
            #[cfg(windows)]
            assert_eq!(find("kite", under(format!("{home}/fun").to_uppercase())), ["Fun/my kites"]);
        });
    }

    /// Skipping a name early must not lose one that would have been found.
    #[test]
    fn the_quick_look_loses_nothing() {
        let names = ["Visual Studio Code", "Firefox", "my-notes_2024.txt", "HolidayPhoto (3).jpg", "Budget.final.v2.xlsx", "über uns.md", "_config.yml", "x"];
        let queries = ["vsc", "firefxo", "frefox", "fierfox", "note", "notes 2024", "photo", "hp3", "bfv", "uber", "config", "confog", "studoi", "x", "final budget", "2024"];
        let (want, turn) = (Want::default(), AtomicU64::new(1));
        let mut hits = 0;
        for q in queries {
            let query = Query { text: q.into(), bits: bits(q.replace(' ', "").as_bytes()), want: &want, newest: false, now: SystemTime::now(), looks: AtomicUsize::new(0), turn: &turn, mine: 1 };
            for n in names.map(search::fold) {
                let s = Some(search::score(q, &n)).filter(|s| *s >= 45.0 || (*s > 30.0 && q.len() > 4));
                assert_eq!(query.score(&n, bits(n.as_bytes())), s, "{q} in {n}");
                hits += s.is_some() as usize;
            }
        }
        assert!(hits > 15);
    }

    /// The user's own files, then what programs have, then guesses.
    #[cfg(windows)]
    #[test]
    fn own_files_come_first() {
        let windows = dirs::ours(&std::env::var("SystemRoot").unwrap());
        let top = std::env::temp_dir().join(format!("zeph-own-{}", std::process::id()));
        fs::create_dir_all(top.join("home")).unwrap();
        let home = dirs::text(&top.join("home")).replace("/AppData/", "/appdata/");
        for n in ["my notepad.txt", "notepda.txt"] {
            fs::write(format!("{home}/{n}"), "").unwrap();
        }
        let mut list = Vec::new();
        index::put(&mut list, &windows, false, b"f notepad.exe\nd System32\n").unwrap();
        index::put(&mut list, &home, false, b"f notepda.txt\nf my notepad.txt\n").unwrap();
        fs::write(index::path(&top), list).unwrap();
        let find = |q: &str, want: Want| find_in(&top, q, &want, 60, &AtomicU64::new(1), 1).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(find("notepad", Want::default()), ["my notepad.txt", "notepad.exe", "notepda.txt"]);
        assert_eq!(find("epad", Want::default()), ["my notepad.txt", "notepad.exe"]);
        assert_eq!(find("", Want { days: Some(1), ..Default::default() }).len(), 2, "programs change all the time");
        assert_eq!(find("", Want { ends: vec!["exe".into()], under: Some(windows.to_uppercase()), ..Default::default() }), ["notepad.exe"]);
        fs::remove_dir_all(top).unwrap();
    }
}
