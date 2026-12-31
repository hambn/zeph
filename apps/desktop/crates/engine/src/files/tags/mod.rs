//! What a file says about itself: who sings, which camera took it, who wrote
//! it. Only the few places that hold this are read, never a whole film.
//!
//! These files come from anywhere, so nothing in them is believed: every
//! place is checked before it is read, and how much is read has an end.

mod film;
mod image;
mod paper;
mod sound;

use crate::kinds::Kind;
use crate::time::{Date, MONTHS};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use sys::guard::guarded;

/// What is said, in the order in which a row shows it. What comes after
/// `Camera` is only shown when it was looked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tag {
    Artist,
    Title,
    Author,
    Album,
    Year,
    People,
    Place,
    Taken,
    Camera,
    Genre,
    Lens,
    Subject,
    Keywords,
    Note,
}

impl Tag {
    pub fn name(self) -> &'static str {
        ["Artist", "Title", "Author", "Album", "Year", "People", "Place", "Taken", "Camera", "Genre", "Lens", "Subject", "Keywords", "Note"][self as usize]
    }

    fn is_shown(self) -> bool {
        self <= Tag::Camera
    }
}

/// Between two of them in a row.
pub const DOT: &str = " · ";
/// More than this is a text of its own.
const LONGEST: usize = 240;
const MOST: usize = 24;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Tags(pub Vec<(Tag, String)>);

impl Tags {
    fn add(&mut self, tag: Tag, text: &str) {
        let mut t = String::new();
        for w in text.split(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}').filter(|w| !w.is_empty()) {
            if t.len() + w.len() > LONGEST {
                // Of one that never ends, as much as fits.
                if t.is_empty() {
                    t.extend(w.chars().take(LONGEST / 4));
                }
                break;
            }
            if !t.is_empty() {
                t.push(' ');
            }
            t += w;
        }
        // Numbers and bytes that some cameras and programs put there.
        let says = t.chars().any(char::is_alphanumeric) && !t.contains('\u{fffd}');
        let low = t.to_lowercase();
        let nothing = ["untitled", "unknown", "unknown artist", "unknown album", "none", "null", "default", "0000"].contains(&low.as_str());
        if says && !nothing && self.0.len() < MOST && !self.0.iter().any(|x| x.1.to_lowercase() == low) {
            self.0.push((tag, t));
        }
    }

    /// "2023:07:14 18:03:11", "2023-07-14T18:03:11Z" and the like.
    fn taken(&mut self, text: &str) {
        if let Some(d) = date(text) && self.get(Tag::Taken).is_none() {
            self.add(Tag::Taken, &format!("{} {} {}", d.day, MONTHS[d.month as usize - 1], d.year));
        }
    }

    /// Of a date, only the year.
    fn year(&mut self, text: &str) {
        let y: String = text.trim().chars().take_while(char::is_ascii_digit).take(4).collect();
        if y.len() == 4 && y != "0000" && self.get(Tag::Year).is_none() {
            self.add(Tag::Year, &y);
        }
    }

    /// Make and model, which often say the same twice.
    fn camera(&mut self, make: &str, model: &str) {
        let (make, model) = (make.trim_matches(['\0', ' ']), model.trim_matches(['\0', ' ']));
        let first = make.split(' ').next().unwrap_or("");
        let twice = model.to_lowercase().starts_with(&first.to_lowercase());
        self.add(Tag::Camera, &if twice { model.to_string() } else { format!("{first} {model}") });
    }

    pub fn get(&self, tag: Tag) -> Option<&str> {
        self.0.iter().find(|t| t.0 == tag).map(|t| t.1.as_str())
    }

    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }

    /// What a row shows, and what is only searched.
    pub fn lines(&self) -> (String, String) {
        let mut all: Vec<&(Tag, String)> = self.0.iter().collect();
        all.sort_by_key(|t| t.0);
        let line = |shown: bool| all.iter().filter(|t| t.0.is_shown() == shown).map(|t| t.1.clone()).collect::<Vec<_>>();
        let mut more = line(false);
        // A day is looked for in more ways than one.
        more.extend(self.get(Tag::Taken).and_then(spoken).map(|d| format!("{}-{:02}-{:02}", d.year, d.month, d.day)));
        (line(true).join(DOT), more.join(DOT))
    }
}

/// "14 July 2023", as it is written above.
fn spoken(t: &str) -> Option<Date> {
    let mut p = t.split(' ');
    let (day, month, year) = (p.next()?.parse().ok()?, p.next()?, p.next()?.parse().ok()?);
    Some(Date { year, month: MONTHS.iter().position(|m| *m == month)? as u32 + 1, day })
}

fn date(t: &str) -> Option<Date> {
    let mut n = t.trim().split(|c: char| !c.is_ascii_digit()).map(|p| p.parse::<u32>().ok());
    let d = Date { year: n.next()?? as i64, month: n.next()??, day: n.next()?? };
    ((1826..2200).contains(&d.year) && (1..=12).contains(&d.month) && (1..=31).contains(&d.day)).then_some(d)
}

/// Whether files that end so say something about themselves. In small letters,
/// without the dot.
pub fn may(end: &str) -> bool {
    match Kind::of(end) {
        Some(Kind::Music) => !["mid", "midi"].contains(&end),
        Some(Kind::Videos) => true,
        Some(Kind::Pictures) => !["svg", "svgz", "ico", "gif", "bmp", "xcf", "psd", "kra"].contains(&end),
        Some(Kind::Documents) => ["pdf", "epub", "docx", "docm", "dotx", "xlsx", "xlsm", "pptx", "pptm", "ppsx", "odt", "ods", "odp", "ott", "odg", "doc", "dot", "xls", "ppt", "pps"].contains(&end),
        _ => false,
    }
}

/// What a file that was opened says about itself. What it is is seen from how
/// it begins, as names are often wrong.
pub fn read(file: &mut File, len: u64) -> Tags {
    let mut t = Tags::default();
    let mut s = Src::new(file, len);
    // What was found before a mistake is as good as the rest.
    let _ = guarded(|| look(&mut s, &mut t));
    t
}

fn look(s: &mut Src, t: &mut Tags) -> Option<()> {
    let head = s.upto(0, 16);
    let at = |i: usize, w: &[u8]| head.get(i..i + w.len()) == Some(w);
    if at(0, b"\xff\xd8\xff") {
        image::jpeg(s, t)
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        image::png(s, t)
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        image::webp(s, t)
    } else if at(0, b"%PDF") {
        paper::pdf(s, t)
    } else if at(0, b"PK\x03\x04") {
        paper::zip(s, t)
    } else if at(0, b"\xd0\xcf\x11\xe0") {
        paper::old_office(s, t)
    } else if at(4, b"ftyp") {
        film::mp4(s, t)
    } else if at(0, b"\x1a\x45\xdf\xa3") {
        film::mkv(s, t)
    } else if [&b"II*\0"[..], b"MM\0*", b"IIU\0", b"IIRO", b"IIRS"].iter().any(|w| at(0, w)) {
        image::tiff(s, t)
    } else {
        sound::read(s, t)
    }
}

// ---- reading parts of a file -------------------------------------------------

/// How much of a file is read at least, as that takes no longer.
const STEP: usize = 16 << 10;
/// No more is read of one file, and not more often.
const ALL: usize = 6 << 20;
const READS: usize = 600;
/// Nor is one piece larger.
const PIECE: usize = 2 << 20;

/// A file, or something taken out of one, to read here and there.
struct Src<'a> {
    file: Option<&'a mut File>,
    len: u64,
    /// What was read last, and where it was.
    from: u64,
    held: Vec<u8>,
    read: usize,
    reads: usize,
}

impl<'a> Src<'a> {
    fn new(file: &'a mut File, len: u64) -> Src<'a> {
        Src { file: Some(file), len, from: 0, held: Vec::new(), read: 0, reads: 0 }
    }

    fn of(b: Vec<u8>) -> Src<'static> {
        Src { file: None, len: b.len() as u64, from: 0, held: b, read: 0, reads: 0 }
    }

    /// So many bytes from there on, or fewer where it ends.
    fn upto(&mut self, at: u64, n: usize) -> &[u8] {
        let n = (n.min(PIECE) as u64).min(self.len.saturating_sub(at)) as usize;
        if n == 0 {
            return &[];
        }
        let held = |s: &Src| at >= s.from && at + n as u64 <= s.from + s.held.len() as u64;
        if !held(self) {
            let want = n.max(STEP);
            let Some(f) = self.file.as_mut().filter(|_| self.read + want <= ALL && self.reads < READS) else { return &[] };
            self.held.clear();
            self.from = at;
            self.reads += 1;
            if f.seek(SeekFrom::Start(at)).is_ok() {
                let _ = f.take(want as u64).read_to_end(&mut self.held);
            }
            self.read += self.held.len();
            if !held(self) {
                return &[];
            }
        }
        let i = (at - self.from) as usize;
        &self.held[i..i + n]
    }

    /// Just so many, or none.
    fn get(&mut self, at: u64, n: usize) -> Option<&[u8]> {
        let b = self.upto(at, n);
        (b.len() == n && n > 0).then_some(b)
    }

    fn le32(&mut self, at: u64) -> Option<u32> {
        le32(self.get(at, 4)?, 0)
    }
}

fn be16(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?))
}

fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?))
}

fn be64(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(i..i.checked_add(8)?)?.try_into().ok()?))
}

fn le16(b: &[u8], i: usize) -> Option<u16> {
    be16(b, i).map(u16::swap_bytes)
}

fn le32(b: &[u8], i: usize) -> Option<u32> {
    be32(b, i).map(u32::swap_bytes)
}

/// Text that says nothing of how it is written: what most programs write now,
/// or else what they wrote before.
fn plain(b: &[u8]) -> String {
    let b = b.split(|c| *c == 0).next().unwrap_or(b);
    std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| *c as char).collect(), String::from)
}

/// In two bytes each, up to the first that is nothing.
fn wide(b: &[u8], little: bool) -> String {
    let all = b.chunks_exact(2).map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) });
    String::from_utf16_lossy(&all.take_while(|c| *c != 0).collect::<Vec<_>>())
}

#[cfg(test)]
pub mod tests;
