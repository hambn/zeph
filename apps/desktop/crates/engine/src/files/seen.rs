//! The text in pictures, films and scanned documents, kept ready to be searched.
//!
//! Reading a picture takes a part of a second, so it is done once, beforehand,
//! by who has the networks for it. The list has the form that `keeper` gives
//! it, and a line goes on with the file's name and its text as it was read. A
//! search compares that by how it looks, see `alike`.

use super::find::{Ask, open};
use super::inside::{Hit, LOOSE, Words, shown};
use super::keeper::{Kept, STAMP, Searching, Taker, when};
use super::list::{Part, Sort, Told, parts};
use super::text::{self, Zip};
use super::{Item, within};
use crate::alike::{alike, nearly, put};
use crate::{dirs, search};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, SystemTime};
use sys::seek::Word;

pub const LIST: &str = "seen";

/// Between two lines of one text.
const NEXT: u8 = 1;
/// No more is kept of one file.
const MOST: usize = 64 << 10;

// ---- keeping it ----------------------------------------------------------------

/// Which files may have text to be seen, by how they end.
fn may(end: &str) -> bool {
    matches!(end, "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "gif" | "bmp" | "pdf") || is_film(end) || holder(end)
}

fn is_film(end: &str) -> bool {
    matches!(end, "mp4" | "m4v" | "mov" | "mkv")
}

/// Documents with pictures in them.
fn holder(end: &str) -> bool {
    matches!(end, "docx" | "docm" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "odt" | "odp" | "ods" | "epub")
}

/// What there is to look at in a file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sight {
    Picture,
    Film,
    Pages,
    /// Pictures inside a document, which `pictures_in` hands out.
    Inside,
}

impl Sight {
    pub fn of(path: &str) -> Sight {
        match text::ending(path.rsplit('/').next().unwrap_or("")).to_lowercase().as_str() {
            "pdf" => Sight::Pages,
            e if is_film(e) => Sight::Film,
            e if holder(e) => Sight::Inside,
            _ => Sight::Picture,
        }
    }
}

/// Hand out the pictures in a document one by one, until one is enough.
pub fn pictures_in(path: &str, each: &mut dyn FnMut(Vec<u8>) -> bool) {
    let Some((mut f, m)) = text::open(path) else { return };
    let Some(mut zip) = Zip::open(&mut f, m.len()) else { return };
    let is = |n: &str| {
        let l = n.to_ascii_lowercase();
        let in_dir = l.contains("/media/") || l.starts_with("pictures/") || l.contains("/images/") || l.starts_with("images/") || l.contains("/image/");
        in_dir && [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp"].iter().any(|e| l.ends_with(e))
    };
    let mut all: Vec<String> = zip.names().filter(|n| is(n)).map(String::from).collect();
    // The tenth comes after the ninth.
    all.sort_by_key(|n| (n.len(), n.clone()));
    for n in all {
        if zip.data(&n).is_some_and(|d| !each(d)) {
            return;
        }
    }
}

/// Reads the text in a file, one line below the other. None when it was told
/// to stop before it was done.
pub type Reader<'a> = &'a mut dyn FnMut(&str, &dyn Fn() -> bool) -> Option<String>;

struct Eyes<'a> {
    version: u64,
    read: Reader<'a>,
}

impl Taker for Eyes<'_> {
    const LIST: &'static str = LIST;
    const LONG: Duration = Duration::from_secs(60);

    fn version(&self) -> u64 {
        self.version
    }

    fn may(&self, end: &str) -> bool {
        may(end)
    }

    fn take(&mut self, path: &str, name: &str, out: &mut Vec<u8>, stop: &dyn Fn() -> bool) -> bool {
        // One that is only here once it is fetched stays where it is.
        if text::open(path).is_none() {
            return true;
        }
        let Some(t) = (self.read)(path, stop) else { return false };
        put_text(out, name, &t);
        true
    }
}

fn put_text(out: &mut Vec<u8>, name: &str, t: &str) {
    let from = out.len();
    out.extend(name.as_bytes());
    let mut sep = 0;
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if out.len() - from + l.len() > MOST {
            break;
        }
        out.push(sep);
        sep = NEXT;
        out.extend(l.bytes().map(|c| if c < b' ' { b' ' } else { c }));
    }
    if sep == 0 {
        out.truncate(from);
    }
}

static KEPT: Kept = Kept::new(LIST, false);

/// Whether text in pictures is kept. What there is goes when it is not. Says
/// whether that is new.
pub fn keep_seen(on: bool) -> bool {
    KEPT.keep(on)
}

/// Read what is new, for hours the first time, until `halt` says so. `version`
/// is another number for other networks, with which all is read again. True
/// when there is more to find.
pub fn read_seen(changed: bool, version: u64, read: Reader, halt: &dyn Fn() -> bool) -> bool {
    KEPT.read(&mut Eyes { version, read }, changed, halt)
}

// ---- searching ---------------------------------------------------------------

/// A word of which one letter may be wrong, found by one of its halves.
struct Near {
    word: Vec<char>,
    halves: [(Word, usize); 2],
}

impl Near {
    /// Shorter ones are too much like others.
    fn new(w: &str) -> Option<Near> {
        let word: Vec<char> = w.chars().collect();
        let mid = word.len() / 2;
        let half = |v: &[char]| Word::new(v.iter().collect::<String>().as_bytes());
        (word.len() >= 6 && word.iter().all(|c| c.is_alphabetic())).then(|| Near { halves: [(half(&word[..mid]), 0), (half(&word[mid..]), mid)], word })
    }

    fn find(&self, text: &str) -> Option<usize> {
        self.halves.iter().find_map(|(half, before)| {
            let mut from = 0;
            while let Some(at) = half.find(text.as_bytes(), from) {
                from = at + half.len();
                // It begins so many letters before this half, or one more or less.
                let begins = |n: usize| if n == 0 { Some(at) } else { text[..at].char_indices().rev().nth(n - 1).map(|c| c.0) };
                let hit = (before.saturating_sub(1)..=before + usize::from(*before > 0)).filter_map(begins).find(|i| nearly(&self.word, text[*i..].chars()));
                if hit.is_some() {
                    return hit;
                }
            }
            None
        })
    }
}

/// What is looked for, as it looks.
struct Query {
    words: Words,
    /// All of it without spaces, as those are easily seen where there are none
    /// and the other way round.
    whole: Option<Word>,
    near: Option<Vec<(Word, Option<Near>)>>,
}

impl Query {
    fn new(a: &Ask) -> Option<Query> {
        let text = alike(a.text);
        let words = Words::new(&text)?;
        let (inner, exact) = search::quoted(&text);
        let all: String = search::words(inner).collect();
        let whole = (!exact && all.chars().count() >= if all.is_ascii() { 6 } else { 3 }).then(|| Word::new(all.as_bytes()));
        let near: Vec<_> = search::words(inner).map(|w| (Word::new(w.as_bytes()), Near::new(w))).collect();
        Some(Query { words, whole, near: (!exact && !a.brief && near.iter().any(|w| w.1.is_some())).then_some(near) })
    }

    /// How good a text is, and in which of its lines. `bare` is only for use in here.
    fn find(&self, text: &str, bare: &mut Vec<u8>) -> Option<(f32, usize)> {
        let line = |t: &[u8], at: usize| t[..at].iter().filter(|c| **c == b'\n').count();
        if let Some((good, at)) = self.words.find(text.as_bytes()) {
            return Some((good, line(text.as_bytes(), at)));
        }
        if let Some(w) = &self.whole {
            bare.clear();
            bare.extend(text.bytes().filter(|c| *c != b' '));
            if let Some(at) = w.find(bare, 0) {
                return Some((1.25, line(bare, at)));
            }
        }
        let mut first = None;
        for (word, near) in self.near.as_ref()? {
            let at = word.find(text.as_bytes(), 0).or_else(|| near.as_ref()?.find(text))?;
            first = first.or(Some(at));
        }
        Some((LOOSE, line(text.as_bytes(), first?)))
    }
}

/// Files with the words to be seen in them, the best first.
pub fn seen(a: &Ask) -> Vec<Hit> {
    let _first = Searching::begin();
    look(&dirs::cache(), a, SystemTime::now()).into_iter().map(|h| h.1).take(a.limit).collect()
}

/// The same with how good each is, as `inside` counts it.
pub fn look(base: &Path, a: &Ask, now: SystemTime) -> Vec<(f32, Hit)> {
    let Some(q) = Query::new(a) else { return Vec::new() };
    let secs = now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (mut text, mut bare) = (Vec::new(), Vec::new());
    let mut all: Vec<(f32, String, String)> = Vec::new();
    let mut part = |p: &Part| {
        if p.sort == Sort::Gone || a.want.under.as_ref().is_some_and(|u| !within(p.dir, u)) || a.turn.load(Relaxed) != a.mine {
            return;
        }
        for l in p.names.split(|c| *c == b'\n') {
            let Some(at) = when(l) else { continue };
            let Some((name, said)) = std::str::from_utf8(&l[STAMP..]).ok().and_then(|l| l.split_once('\0')) else { continue };
            if !a.want.name(false, &name.to_lowercase()) {
                continue;
            }
            text.clear();
            put(said, &mut text);
            text.iter_mut().filter(|c| **c == NEXT).for_each(|c| *c = b'\n');
            let Some((good, n)) = std::str::from_utf8(&text).ok().and_then(|t| q.find(t, &mut bare)) else { continue };
            let days = secs.saturating_sub(at) as f32 / 86400.0;
            let much = good * 4.0 + 5.0 / (1.0 + days / 30.0) - if good > LOOSE { 0.0 } else { 1000.0 };
            let line = said.split(NEXT as char).nth(n).unwrap_or("");
            // The one that was meant, in one that is long.
            let at = search::words(a.text.trim_matches('"')).filter_map(|w| place(line, w)).min().unwrap_or(0);
            all.push((much, format!("{}/{name}", p.dir.trim_end_matches('/')), shown(line.as_bytes(), at)));
        }
    };
    for o in open(base, LIST) {
        let told = Told::by(&o.news);
        parts(&o.news).for_each(|p| part(&p));
        let _ = o.list.each(|p| {
            if !told.has(p.dir) {
                part(&p);
            }
        });
    }
    if a.turn.load(Relaxed) != a.mine {
        return Vec::new();
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let there = |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| a.want.facts(&m, now));
    all.into_iter().filter(|h| there(&h.1)).take(a.limit * 2).map(|(much, path, line)| (much, Hit { item: Item::new(path, false), line, at: 0 })).collect()
}

/// Where a word is in a line, as far as that is simple.
fn place(line: &str, word: &str) -> Option<usize> {
    let low = word.to_lowercase();
    line.char_indices().map(|c| c.0).find(|i| line[*i..].chars().flat_map(char::to_lowercase).take(low.chars().count()).eq(low.chars()))
}

#[cfg(test)]
mod tests;
