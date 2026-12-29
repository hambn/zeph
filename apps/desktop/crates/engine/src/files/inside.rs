//! Searching what is in the files.
//!
//! Nothing is kept ready for it: an index of all words would be as large as the
//! files are, and work all the time. The files are read when somebody searches,
//! those first that are most likely meant, and it ends when enough was found.

use super::details::Searching;
use super::find::{Ask, Open, Want, open};
use super::index::{FILLED, OWN, REST, Tells};
use super::list::{Line, Part, Sort as PartSort, Told, lines, parts};
use super::text::{self, MOST, Sort};
use super::{Item, helping, within};
use crate::{dirs, os, search};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};
use sys::seek::Word;

/// A file with the words in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub item: Item,
    /// Where they are, or as much of that as fits.
    pub line: String,
    /// How far into the text of the file.
    pub at: usize,
}

/// How long it may take, and how much may be read, when only a few are wanted
/// and otherwise.
const BRIEF: (Duration, u64) = (Duration::from_secs(3), 400 << 20);
const FULL: (Duration, u64) = (Duration::from_secs(10), 2 << 30);
/// Found files are told about this often.
const STEP: Duration = Duration::from_millis(250);
const THREADS: usize = 4;
/// Past so many times what is wanted the words are common, and the best ones
/// were read first.
const ENOUGH: usize = 4;
/// How long a search that went through everything helps the next one.
const FRESH: Duration = Duration::from_secs(30);
const LONGEST: usize = 180;

// ---- what to look for --------------------------------------------------------

/// A word in all the ways it may be written.
struct Forms(Vec<Word>);

impl Forms {
    fn new(w: &str) -> Forms {
        let low = w.to_lowercase();
        let mut v = vec![low.clone(), w.to_uppercase(), search::fold(w), low.replace('ی', "ي").replace('ک', "ك")];
        // Halves of a Persian word are kept apart by something unseen.
        if !low.is_ascii() {
            v.push(low.replace(' ', "\u{200c}"));
        }
        let mut c = low.chars();
        v.extend(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()));
        v.iter_mut().for_each(|w| w.make_ascii_lowercase());
        let mut had = HashSet::new();
        Forms(v.into_iter().filter(|w| !w.is_empty() && had.insert(w.clone())).map(|w| Word::new(w.as_bytes())).collect())
    }

    fn find(&self, text: &[u8], from: usize) -> Option<usize> {
        self.0.iter().filter_map(|w| w.find(text, from)).min()
    }
}

struct Words {
    /// All of it as one, when it is several.
    whole: Option<Forms>,
    /// Each, the longest first, as that is the rarest.
    each: Vec<Forms>,
    /// It was put in quotes: only the whole counts.
    exact: bool,
}

impl Words {
    fn new(text: &str) -> Option<Words> {
        let quoted = text.trim().strip_prefix('"').map(|t| t.trim_end_matches('"'));
        let mut each: Vec<&str> = quoted.unwrap_or(text).split(|c: char| c.is_whitespace() || c == '\u{200c}').filter(|w| !w.is_empty()).take(16).collect();
        let whole = each.join(" ");
        if whole.chars().count() < 3 {
            return None;
        }
        each.sort_by_key(|w| std::cmp::Reverse(w.len()));
        Some(Words { whole: (each.len() > 1).then(|| Forms::new(&whole)), each: each.into_iter().map(Forms::new).collect(), exact: quoted.is_some() })
    }

    /// Where they are best, and how good that is: 3 for just what was typed, 2
    /// for a whole line with all of them, 1 for anywhere.
    fn find(&self, text: &[u8]) -> Option<(f32, usize)> {
        let (longest, others) = self.each.split_first()?;
        let first = longest.find(text, 0)?;
        let Some(whole) = &self.whole else {
            // One that begins with it, among the first of them.
            let mut at = first;
            for _ in 0..50 {
                if at == 0 || !text[at - 1].is_ascii_alphanumeric() {
                    return Some((3.0, at));
                }
                let Some(next) = longest.find(text, at + 1) else { break };
                at = next;
            }
            return Some((1.5, first));
        };
        if let Some(at) = whole.find(text, 0) {
            return Some((3.0, at));
        }
        if self.exact || others.iter().any(|w| w.find(text, 0).is_none()) {
            return None;
        }
        let mut at = first;
        for _ in 0..200 {
            let (from, to) = line(text, at);
            if others.iter().all(|w| w.find(&text[from..to], 0).is_some()) {
                return Some((2.0, at));
            }
            let Some(next) = longest.find(text, to) else { break };
            at = next;
        }
        Some((1.0, first))
    }
}

/// The line that a place is in.
fn line(text: &[u8], at: usize) -> (usize, usize) {
    let from = text[..at].iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
    (from, text[at..].iter().position(|c| *c == b'\n').map_or(text.len(), |i| at + i))
}

/// That line as it is shown: without what is before it, and not all of a long one.
fn shown(text: &[u8], at: usize) -> String {
    let (mut from, to) = line(text, at);
    let inner = |i: usize| text.get(i).is_some_and(|c| c & 0xc0 == 0x80);
    let mut out = String::new();
    if at - from > 60 {
        from = at - 40;
        // From the beginning of a word, or at least of a letter.
        from += text[from..at].iter().position(|c| *c == b' ').map_or(0, |i| i + 1);
        while inner(from) {
            from += 1;
        }
        out.push('…');
    }
    let mut end = to.min(from + LONGEST);
    while inner(end) {
        end -= 1;
    }
    for w in String::from_utf8_lossy(&text[from..end]).split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() && out != "…" {
            out.push(' ');
        }
        out += w;
    }
    out
}

// ---- where to look -----------------------------------------------------------

/// A file to read, and how likely it is meant.
struct Try {
    much: f32,
    /// Where its folder and its name are among the names.
    dir: u32,
    name: u32,
    len: u16,
    sort: Sort,
}

/// All of them. There may be a hundred thousand, so each folder is there once.
#[derive(Default)]
struct Tries {
    names: String,
    all: Vec<Try>,
}

impl Tries {
    fn path(&self, t: &Try) -> String {
        let dir = self.names[t.dir as usize..].split('\n').next().unwrap_or("");
        format!("{dir}/{}", &self.names[t.name as usize..][..t.len as usize])
    }
}

/// Whether there may be something for people in one of the other folders.
fn worth(dir: &str, home: &str) -> bool {
    let Some(inner) = dir.strip_prefix(home) else { return false };
    let mut parts = inner.split('/');
    !inner.contains("/AppData/Local") && !parts.any(|p| FILLED.contains(&p) || [".git", "Trash", ".cargo", ".rustup", ".npm", ".steam", "Steam"].contains(&p) || p.to_ascii_lowercase().contains("cache"))
}

struct Collect<'a> {
    want: &'a Want,
    used: HashMap<&'a str, f32>,
    warm: HashMap<&'a str, f32>,
    /// Folders that take long to read from.
    far: Vec<String>,
    home: String,
    now: SystemTime,
    /// What is known of each ending.
    ends: HashMap<String, Option<Sort>>,
}

impl<'a> Collect<'a> {
    fn new(a: &Ask<'a>) -> Collect<'a> {
        let mut warm: HashMap<&str, f32> = HashMap::new();
        for (p, much) in a.used {
            let dir = p.rsplit_once('/').map_or("", |p| p.0);
            let w = warm.entry(dir).or_default();
            *w = w.max(*much);
        }
        Collect {
            want: a.want,
            used: a.used.iter().map(|u| (u.0.as_str(), u.1)).collect(),
            warm,
            far: os::files::roots().all.into_iter().filter(|r| r.tells == Tells::Far).map(|r| r.path).collect(),
            home: dirs::text(&dirs::home()),
            now: SystemTime::now(),
            ends: HashMap::new(),
        }
    }

    fn sort(&mut self, name: &str) -> Option<Sort> {
        let end = text::ending(name);
        if let Some(s) = self.ends.get(end) {
            return *s;
        }
        let s = Sort::of(&end.to_lowercase());
        self.ends.insert(end.to_string(), s);
        s
    }

    fn part(&mut self, p: &Part, rest: bool, out: &mut Tries) {
        let fits = match &self.want.under {
            Some(u) => within(p.dir, u),
            None => !(rest && !worth(p.dir, &self.home)) && !self.far.iter().any(|f| within(p.dir, f)),
        };
        if !fits || os::files::asleep(p.dir) {
            return;
        }
        // What changed lately, then the older the later.
        let age = self.now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64).saturating_sub(p.time);
        let days = if p.time < 2 { 365.0 } else { age as f32 / 86400e9 };
        let folder = self.warm.get(p.dir).map_or(0.0, |w| 1.0 + w) + 1.0 / (1.0 + days / 30.0);
        let base = p.dir.trim_end_matches('/');
        let mut told = None;
        for Line { dir, name, .. } in lines(p.names) {
            let Some(name) = std::str::from_utf8(name).ok().filter(|_| !dir) else { continue };
            let Some(sort) = self.sort(name) else { continue };
            if self.want.any() && !self.want.name(false, &name.to_lowercase()) {
                continue;
            }
            // Only a folder with a used file in it is worth asking.
            let used = if folder < 1.0 || self.used.is_empty() { None } else { self.used.get(format!("{base}/{name}").as_str()) };
            let dir = *told.get_or_insert_with(|| {
                let at = out.names.len();
                out.names += base;
                out.names.push('\n');
                at as u32
            });
            out.all.push(Try { much: folder + used.map_or(0.0, |u| 5.0 + u), dir, name: out.names.len() as u32, len: name.len() as u16, sort });
            out.names += name;
        }
    }

    /// Every file of a list that may have words in it, the likely ones first.
    fn all(&mut self, base: &Path, list: &str) -> Tries {
        let mut out = Tries::default();
        for Open { list: all, news, .. } in open(base, list) {
            let told = Told::by(&news);
            parts(&news).filter(|p| p.sort != PartSort::Gone).for_each(|p| self.part(&p, list == REST, &mut out));
            let _ = all.each(|p| {
                if !told.has(p.dir) {
                    self.part(&p, list == REST, &mut out);
                }
            });
        }
        out.all.sort_unstable_by(|a, b| b.much.total_cmp(&a.much));
        out
    }
}

// ---- searching ---------------------------------------------------------------

/// The last search that went through everything, and all that it found.
struct Last {
    text: String,
    want: Want,
    brief: bool,
    at: Instant,
    paths: HashSet<String>,
}
static LAST: Mutex<Option<Last>> = Mutex::new(None);

/// There are other files now, or nobody searches any more.
pub fn renew() {
    *LAST.lock().unwrap() = None;
}

/// What a longer text can be found in only.
fn before(a: &Ask) -> Option<HashSet<String>> {
    let last = LAST.lock().unwrap();
    let l = last.as_ref().filter(|l| l.at.elapsed() < FRESH && l.want == *a.want && (a.brief || !l.brief))?;
    (a.text.len() > l.text.len() && a.text.starts_with(&l.text) && !l.text.contains('"') && !a.text.contains('"')).then(|| l.paths.clone())
}

/// Files with the words in them, the best first. `tell` is handed those found
/// so far now and then; they keep their places. Ends early when `turn` moves.
pub fn inside(a: &Ask, tell: impl FnMut(Vec<Hit>)) -> Vec<Hit> {
    inside_in(&dirs::cache(), a, tell)
}

pub fn inside_in(base: &Path, a: &Ask, mut tell: impl FnMut(Vec<Hit>)) -> Vec<Hit> {
    let Some(words) = Words::new(a.text) else { return Vec::new() };
    let _first = Searching::begin();
    let mut collect = Collect::new(a);
    let old = before(a);
    let (time, bytes) = if a.brief { BRIEF } else { FULL };
    let mut run = Run { a, words, now: collect.now, begun: Instant::now(), time, bytes, read: AtomicU64::new(0), cut: AtomicBool::new(false), found: Mutex::new(Vec::new()), count: AtomicUsize::new(0) };
    let mut out = Vec::new();
    for list in [OWN, REST] {
        // Hidden files and those of programs only when somebody looks for more.
        if list == REST && a.brief && a.want.under.is_none() || run.over() {
            continue;
        }
        let mut all = collect.all(base, list);
        if let Some(old) = &old {
            let mut v = std::mem::take(&mut all.all);
            v.retain(|t| old.contains(&all.path(t)));
            all.all = v;
        }
        run.go(&all, &mut out, &mut tell);
        run.settle(&mut out);
    }
    if run.stopped() {
        return Vec::new();
    }
    let paths: HashSet<String> = run.found.get_mut().unwrap().drain(..).map(|f| f.1.item.path).collect();
    let all = !run.cut.load(Relaxed);
    *LAST.lock().unwrap() = all.then(|| Last { text: a.text.into(), want: a.want.clone(), brief: a.brief, at: Instant::now(), paths });
    out
}

struct Run<'a> {
    a: &'a Ask<'a>,
    words: Words,
    now: SystemTime,
    begun: Instant,
    time: Duration,
    bytes: u64,
    read: AtomicU64,
    /// Not everything was looked at.
    cut: AtomicBool,
    found: Mutex<Vec<(f32, Hit)>>,
    count: AtomicUsize,
}

impl Run<'_> {
    /// Something else is searched by now.
    fn stopped(&self) -> bool {
        self.a.turn.load(Relaxed) != self.a.mine
    }

    fn over(&self) -> bool {
        if self.stopped() {
            return true;
        }
        let enough = self.count.load(Relaxed) >= self.a.limit * ENOUGH || self.read.load(Relaxed) > self.bytes || self.begun.elapsed() > self.time;
        if enough {
            self.cut.store(true, Relaxed);
        }
        enough
    }

    fn go(&self, all: &Tries, out: &mut Vec<Hit>, tell: &mut dyn FnMut(Vec<Hit>)) {
        let at = AtomicUsize::new(0);
        let work = |soon: &mut dyn FnMut()| {
            let mut b = Vec::new();
            while let Some(t) = all.all.get(at.fetch_add(1, Relaxed)).filter(|_| !self.over()) {
                self.look(all.path(t), t, &mut b);
                // One large file is no reason to hold on to so much.
                if b.capacity() > MOST / 4 {
                    b = Vec::new();
                }
                soon();
            }
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, THREADS).min(1 + all.all.len() / 8);
        std::thread::scope(|s| {
            for _ in 1..threads {
                let _ = std::thread::Builder::new().stack_size(1 << 20).spawn_scoped(s, || {
                    sys::lower_priority();
                    helping(|| work(&mut || {}));
                });
            }
            let mut last = Instant::now();
            work(&mut || {
                if last.elapsed() > STEP && !self.stopped() {
                    last = Instant::now();
                    let had = out.len();
                    self.settle(out);
                    if out.len() > had {
                        tell(out.clone());
                    }
                }
            });
        });
    }

    /// Add the best of what is new.
    fn settle(&self, out: &mut Vec<Hit>) {
        let mut v: Vec<(f32, Hit)> = self.found.lock().unwrap().iter().filter(|f| !out.iter().any(|o| o.item.path == f.1.item.path)).cloned().collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        let room = self.a.limit.saturating_sub(out.len());
        out.extend(v.into_iter().take(room).map(|f| f.1));
    }

    fn look(&self, path: String, t: &Try, b: &mut Vec<u8>) {
        let Some((mut file, m)) = text::open(&path) else { return };
        if self.a.want.any() && !self.a.want.facts(&m, self.now) {
            return;
        }
        if !text::read(&path, t.sort, &mut file, &m, b, &|| self.over()) {
            return;
        }
        self.read.fetch_add(b.len() as u64, Relaxed);
        let Some((good, at)) = self.words.find(b) else { return };
        let days = m.modified().ok().and_then(|t| self.now.duration_since(t).ok()).map_or(0.0, |d| d.as_secs_f32() / 86400.0);
        let hit = Hit { item: Item::new(path, false), line: shown(b, at), at };
        self.count.fetch_add(1, Relaxed);
        self.found.lock().unwrap().push((good * 4.0 + t.much + 4.0 / (1.0 + days / 30.0), hit));
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::Tells;
    use super::super::scene::Scene;
    use super::super::text::tests::zip;
    use super::*;

    fn put(s: &Scene, p: &str, t: &[u8]) {
        s.file(p);
        std::fs::write(s.at(p), t).unwrap();
    }

    fn found(s: &Scene, q: &str, want: Want) -> Vec<(String, String)> {
        *LAST.lock().unwrap() = None;
        let ask = Ask { text: q, want: &want, limit: 20, brief: false, used: &[], turn: &AtomicU64::new(1), mine: 1 };
        inside_in(&s.base, &ask, |_| {}).into_iter().map(|h| (h.item.path[s.home.len() + 1..].to_string(), h.line)).collect()
    }

    #[test]
    fn words_in_files_are_found() {
        let s = Scene::new("inside", Tells::Time);
        put(&s, "notes/day.txt", b"First line\n\tcall the Plumber about\r\nthe sink");
        put(&s, "notes/other.md", b"sink\n\nand the plumber, later");
        put(&s, "code/main.rs", "fn main() {\n    let größe = 5; // ÜBER\n}".as_bytes());
        put(&s, "code/tool", b"\x7fELF\0plumber");
        put(&s, "pic.png", b"plumber");
        put(&s, "letter.docx", &zip(&[("word/document.xml", "<w:p>The plumber&apos;s bill</w:p>")]));
        put(&s, ".hidden/conf", b"plumber = yes");
        s.list();
        let names = |q: &str| found(&s, q, Want::default()).into_iter().map(|f| f.0).collect::<Vec<_>>();
        let day = found(&s, "the plumber about", Want::default());
        assert_eq!(day, [("notes/day.txt".to_string(), "call the Plumber about".to_string())]);
        assert_eq!(found(&s, "plumber's", Want::default()), [("letter.docx".to_string(), "The plumber's bill".to_string())]);
        // Both are in it, but the line of one has them all.
        put(&s, "notes/sink.txt", b"the sink of the plumber");
        s.list();
        let v = names("plumber sink");
        assert_eq!((v.len(), v[0].as_str()), (3, "notes/sink.txt"));
        assert_eq!(names("\"the plumber\"").len(), 4);
        assert_eq!(names("über"), ["code/main.rs"]);
        assert_eq!(names("GRÖSSE").len() + names("pl").len() + names("zebra").len(), 0);
        assert_eq!(names("GRÖßE"), ["code/main.rs"]);
        put(&s, "notes/fa.txt", "من می\u{200c}خواهم كتاب".as_bytes());
        s.list();
        assert_eq!([names("می خواهم"), names("می\u{200c}خواهم"), names("کتاب من")], [["notes/fa.txt"]; 3]);
        assert_eq!(names("plumber").len(), 4);
        let only = |w: Want| found(&s, "plumber", w).into_iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(only(Want { ends: vec!["md".into()], ..Want::default() }), ["notes/other.md"]);
        assert_eq!(only(Want { under: Some(s.at(".hidden")), ..Want::default() }), [".hidden/conf"]);
        assert_eq!(only(Want { over: Some(1 << 20), ..Want::default() }).len(), 0);
    }

    #[test]
    fn it_ends_when_something_else_is_typed() {
        let s = Scene::new("inside-ends", Tells::Time);
        (0..50).for_each(|i| put(&s, &format!("{i}.txt"), b"a common word"));
        s.list();
        let want = Want::default();
        let turn = AtomicU64::new(2);
        let ask = |mine, limit| Ask { text: "common", want: &want, limit, brief: true, used: &[], turn: &turn, mine };
        assert_eq!(inside_in(&s.base, &ask(1, 20), |_| {}).len(), 0);
        assert_eq!(inside_in(&s.base, &ask(2, 5), |_| {}).len(), 5);
    }

    #[test]
    fn long_lines_are_cut() {
        let t = format!("{}über words {}\nnext", "ä bc ".repeat(40), "ö".repeat(300));
        let at = t.find("words").unwrap();
        let l = shown(t.as_bytes(), at);
        assert!(l.starts_with('…') && l.contains("über words ö") && l.len() < LONGEST + 10 && !l.contains('\u{fffd}'), "{l}");
        assert_eq!(shown(b"a\n  b\tc \r\nd", 5), "b c");
    }

    /// `ZEPH_LISTS=… ZEPH_FIND=a,b`: how long this takes here.
    #[test]
    #[ignore]
    fn measure_inside() {
        let base = std::path::PathBuf::from(std::env::var("ZEPH_LISTS").unwrap());
        for q in std::env::var("ZEPH_FIND").unwrap().split(',') {
            for brief in [true, false] {
                let t = Instant::now();
                let want = Want::default();
                let mut first = None;
                let v = inside_in(&base, &Ask { text: q, want: &want, limit: if brief { 5 } else { 30 }, brief, used: &[], turn: &AtomicU64::new(1), mine: 1 }, |_| first = first.or(Some(t.elapsed())));
                let most = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find_map(|l| l.strip_prefix("VmHWM:").map(|l| l.trim().to_string()));
                println!("{q:?} brief {brief}: {} in {:?}, first told {first:?}, at most {most:?}", v.len(), t.elapsed());
            }
        }
    }
}
