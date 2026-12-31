//! The words in a file: as they are there, or taken out of a document.

use super::pdf;
use crate::kinds::Kind;
use crate::net::markup::unescape;
use crate::{dirs, md5, mime, os, room};
use std::fs::{File, Metadata};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};
use sys::guard::guarded;
use sys::inflate::inflate;
use sys::pack::{pack, unpack};

/// How the words are in a file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sort {
    Plain,
    /// Nothing tells that it is text, or that it is not.
    Perhaps,
    Letter,
    Sheet,
    Slides,
    /// The formats of LibreOffice, which are all alike.
    Open,
    Book,
    Pdf,
}

/// No more of a file is read than this. Longer ones are logs and data.
pub const MOST: usize = 2 << 20;
/// No more is taken out of a document.
const TAKEN: usize = 1 << 20;
/// Larger documents are mostly pictures.
const LARGEST: u64 = 30 << 20;

impl Sort {
    /// By how the name ends, in small letters without the dot. None when there
    /// are no words in such a file.
    pub fn of(end: &str) -> Option<Sort> {
        Some(match end {
            "" => Sort::Perhaps,
            "docx" | "docm" | "dotx" => Sort::Letter,
            "xlsx" | "xlsm" => Sort::Sheet,
            "pptx" | "pptm" | "ppsx" => Sort::Slides,
            "odt" | "ods" | "odp" | "ott" => Sort::Open,
            "epub" => Sort::Book,
            "pdf" => Sort::Pdf,
            _ => match (Kind::of(end), mime::of_ending(end)) {
                (Some(Kind::Code), _) => Sort::Plain,
                (Some(Kind::Pictures | Kind::Videos | Kind::Music | Kind::Archives), _) => return None,
                (_, m) if mime::is_text(m) => Sort::Plain,
                (None, mime::UNKNOWN) => Sort::Perhaps,
                _ => return None,
            },
        })
    }

    pub fn is_document(self) -> bool {
        !matches!(self, Sort::Plain | Sort::Perhaps)
    }
}

/// How a name ends, without the dot. "" when it does not say what the file is.
pub fn ending(name: &str) -> &str {
    name.rsplit_once('.').filter(|e| !e.0.is_empty() && e.1.len() < 12).map_or("", |e| e.1)
}

/// What a file says around a place that was found in it.
pub fn near(path: &str, at: usize) -> Option<String> {
    let (mut f, m) = open(path)?;
    let sort = Sort::of(&ending(path.rsplit('/').next()?).to_lowercase())?;
    let mut b = Vec::new();
    if !read(path, sort, &mut f, &m, &mut b, &|| false) {
        return None;
    }
    let at = at.min(b.len());
    let mut from = at;
    for _ in 0..if sort.is_document() { 1 } else { 4 } {
        from = b[..from.saturating_sub(1)].iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
    }
    // In the middle of a long line.
    if at - from > 300 {
        from = at - 80;
        from += b[from..at].iter().position(|c| *c == b' ').map_or(0, |i| i + 1);
    }
    let end = b.len().min(from + 8000);
    Some(String::from_utf8_lossy(&b[from..end]).lines().skip_while(|l| l.trim().is_empty()).take(60).map(|l| l.chars().take(400).collect::<String>().replace('\t', "    ")).collect::<Vec<_>>().join("\n"))
}

/// The words of a file that was opened, put into `to`. False when there are
/// none, or when `over` said to stop.
pub fn read(path: &str, sort: Sort, file: &mut File, m: &Metadata, to: &mut Vec<u8>, over: &dyn Fn() -> bool) -> bool {
    to.clear();
    if sort.is_document() {
        return m.len() <= LARGEST && document(path, sort, file, m, to, over);
    }
    if sort == Sort::Perhaps && (file.take(1024).read_to_end(to).is_err() || !is_text(to)) {
        return false;
    }
    let left = (MOST - to.len()) as u64;
    to.reserve((m.len().min(MOST as u64) as usize + 1).saturating_sub(to.len()));
    if file.take(left).read_to_end(to).is_err() {
        return false;
    }
    if let Some(t) = wide(to) {
        *to = t.into_bytes();
    }
    // Something else under a name like that.
    !to[..to.len().min(1024)].contains(&0)
}

fn is_text(head: &[u8]) -> bool {
    !head.contains(&0) || wide(head).is_some()
}

/// Text in two bytes each, as some programs on Windows write it.
fn wide(b: &[u8]) -> Option<String> {
    let of = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    match b.get(..2)? {
        [0xff, 0xfe] => Some(of(u16::from_le_bytes)),
        [0xfe, 0xff] => Some(of(u16::from_be_bytes)),
        _ => None,
    }
}

// ---- what was taken out before -----------------------------------------------

const MONTH: Duration = Duration::from_secs(30 * 86400);
/// How much there is. None until it was looked at.
static HELD: Mutex<Option<u64>> = Mutex::new(None);

/// Take the words out of a document, or remember them from the last time.
fn document(path: &str, sort: Sort, file: &mut File, m: &Metadata, to: &mut Vec<u8>, over: &dyn Fn() -> bool) -> bool {
    let when = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let dir = dirs::cache().join("words-in");
    let kept = dir.join(md5::hex(format!("{path}\n{when}\n{}", m.len()).as_bytes()));
    if let Ok(p) = std::fs::read(&kept) && let Some((len, d)) = p.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        if len <= TAKEN && unpack(d, len, to) {
            return !to.is_empty();
        }
    }
    to.clear();
    // Never several large ones in memory.
    static LARGE: Mutex<()> = Mutex::new(());
    let _alone = (m.len() > LARGEST / 8).then(|| LARGE.lock());
    let mut text = guarded(|| take_out(sort, file, m.len(), over)).flatten().unwrap_or_default();
    if over() {
        return false;
    }
    let end = (0..=TAKEN.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
    text.truncate(end);
    keep(&dir, &kept, text.as_bytes());
    *to = text.into_bytes();
    !to.is_empty()
}

fn keep(dir: &Path, file: &Path, text: &[u8]) {
    let mut packed = (text.len() as u32).to_le_bytes().to_vec();
    pack(text, &mut packed);
    // Even an empty one takes a piece of the drive.
    let size = (packed.len() as u64).next_multiple_of(4096);
    let mut held = HELD.lock().unwrap();
    let all = held.get_or_insert_with(|| {
        let _ = std::fs::create_dir_all(dir);
        tidy(dir)
    });
    if *all + size > room::TEXTS {
        return;
    }
    // Whole or not at all: another search may read it at the same time.
    let part = file.with_extension("part");
    if dirs::private_file(&part).and_then(|mut f| f.write_all(&packed)).and_then(|_| std::fs::rename(&part, file)).is_ok() {
        *all += size;
    }
}

/// Remove what was taken out long ago: the document may be gone. Gives how much
/// is left.
fn tidy(dir: &Path) -> u64 {
    let mut all = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|t| t > MONTH)) {
            let _ = std::fs::remove_file(e.path());
        } else {
            all += m.len().next_multiple_of(4096);
        }
    }
    all
}

/// Forget all of it, as when files are not to be looked into any more.
pub fn forget() {
    *HELD.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(dirs::cache().join("words-in"));
}

// ---- documents ---------------------------------------------------------------

fn take_out(sort: Sort, file: &mut File, len: u64, over: &dyn Fn() -> bool) -> Option<String> {
    if sort == Sort::Pdf {
        let mut b = Vec::with_capacity(len as usize);
        file.take(LARGEST).read_to_end(&mut b).ok()?;
        return pdf::text(&b, TAKEN, over);
    }
    let mut zip = Zip::open(file, len)?;
    let mut out = String::new();
    let named = |zip: &Zip, f: &dyn Fn(&str) -> bool| {
        let mut v: Vec<String> = zip.all.iter().map(|e| e.name.clone()).filter(|n| f(n)).collect();
        // Slide 10 comes after slide 9.
        v.sort_by_key(|n| (n.len(), n.clone()));
        v
    };
    let parts = match sort {
        Sort::Letter => named(&zip, &|n| ["word/document.xml", "word/footnotes.xml", "word/endnotes.xml", "word/comments.xml"].contains(&n)),
        Sort::Open => vec!["content.xml".into()],
        Sort::Slides => named(&zip, &|n| (n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/")) && n.ends_with(".xml")),
        Sort::Book => zip.all.iter().map(|e| e.name.clone()).filter(|n| [".xhtml", ".html", ".htm"].iter().any(|e| n.ends_with(e))).collect(),
        _ => {
            let shared = zip.read("xl/sharedStrings.xml").map(|x| {
                let mut t = String::new();
                words(&x, &mut t);
                t
            });
            // One line for each, as `words` makes them.
            let shared: Vec<&str> = shared.as_deref().unwrap_or("").split('\n').collect();
            for n in named(&zip, &|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")) {
                if over() || out.len() > TAKEN {
                    break;
                }
                zip.read(&n).iter().for_each(|x| cells(x, &shared, &mut out));
            }
            Vec::new()
        }
    };
    for p in parts {
        if over() || out.len() > TAKEN {
            break;
        }
        if let Some(x) = zip.read(&p) {
            words(&x, &mut out);
            out.push('\n');
        }
    }
    Some(out)
}

struct Entry {
    name: String,
    packed: bool,
    at: u64,
    len: u64,
}

pub(super) struct Zip<'a> {
    file: &'a mut File,
    all: Vec<Entry>,
}

fn n16(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}

fn n32(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64)
}

impl Zip<'_> {
    pub(super) fn open(file: &mut File, len: u64) -> Option<Zip<'_>> {
        let mut zip = Zip { file, all: Vec::new() };
        let tail = zip.bytes(len.saturating_sub(66_000), len.min(66_000))?;
        let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (size, at) = (n32(&tail, end + 12)?, n32(&tail, end + 16)?);
        let table = zip.bytes(at, size.min(8 << 20))?;
        let mut i = 0;
        while table.get(i..i + 4) == Some(b"PK\x01\x02") {
            let (name, more, note) = (n16(&table, i + 28)?, n16(&table, i + 30)?, n16(&table, i + 32)?);
            let text = String::from_utf8_lossy(table.get(i + 46..i + 46 + name)?).into_owned();
            zip.all.push(Entry { name: text, packed: n16(&table, i + 10)? == 8, at: n32(&table, i + 42)?, len: n32(&table, i + 20)? });
            i += 46 + name + more + note;
        }
        Some(zip)
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.all.iter().map(|e| e.name.as_str())
    }

    /// How much room it takes in there.
    pub(super) fn size(&self, name: &str) -> Option<u64> {
        self.all.iter().find(|e| e.name == name).map(|e| e.len)
    }

    fn bytes(&mut self, at: u64, len: u64) -> Option<Vec<u8>> {
        let mut b = Vec::new();
        self.file.seek(SeekFrom::Start(at)).ok()?;
        self.file.take(len).read_to_end(&mut b).ok()?;
        (b.len() as u64 == len).then_some(b)
    }

    pub(super) fn read(&mut self, name: &str) -> Option<String> {
        let b = self.data(name)?;
        Some(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }

    pub(super) fn data(&mut self, name: &str) -> Option<Vec<u8>> {
        let e = self.all.iter().find(|e| e.name == name)?;
        let (at, len, packed) = (e.at, e.len, e.packed);
        let head = self.bytes(at, 30)?;
        let from = at + 30 + n16(&head, 26)? as u64 + n16(&head, 28)? as u64;
        let b = self.bytes(from, Some(len).filter(|l| *l <= LARGEST)?)?;
        if packed { inflate(&b, 32 << 20) } else { Some(b) }
    }
}

/// A tag's name without what is before a colon, and whether it ends something.
fn tag(t: &str) -> (&str, bool) {
    let (t, end) = t.strip_prefix('/').map_or((t, false), |t| (t, true));
    let name = &t[..t.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(t.len())];
    (name.rsplit(':').next().unwrap_or(name), end)
}

/// The words between the tags, with a line for each paragraph.
fn words(xml: &str, out: &mut String) {
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        push(&rest[..i], out);
        rest = &rest[i + 1..];
        let Some(end) = (if rest.starts_with("!--") { rest.find("-->").map(|e| e + 2) } else { rest.find('>') }) else { return };
        let inner = &rest[..end];
        rest = &rest[end + 1..];
        match tag(inner) {
            ("p" | "h" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "div" | "tr" | "si" | "title" | "table-row", true) | ("br" | "line-break", false) => out.push('\n'),
            ("tab" | "s" | "cr", false) | ("tc" | "td" | "th" | "table-cell", true) => out.push(' '),
            // Not for people.
            (name @ ("style" | "script" | "instrText" | "delText" | "binaryItem"), false) if !inner.ends_with('/') => {
                let close = format!("{name}>");
                let Some(e) = rest.find(&close) else { return };
                rest = &rest[e + close.len()..];
            }
            _ => {}
        }
    }
}

/// What is between two tags. How its lines are broken says nothing.
fn push(t: &str, out: &mut String) {
    if t.bytes().all(|c| c.is_ascii_whitespace()) {
        if t.contains(' ') && !t.contains('\n') {
            out.push(' ');
        }
        return;
    }
    let t = if t.contains('&') { unescape(t) } else { t.into() };
    out.extend(t.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }));
}

/// A table, with a line for each row.
fn cells(xml: &str, shared: &[&str], out: &mut String) {
    let mut line = String::new();
    for row in xml.split("</row>") {
        for c in row.split("<c ").skip(1) {
            let head = &c[..c.find('>').unwrap_or(0)];
            let inner = |open: &str, close: &str| c.split_once(open).and_then(|c| c.1.split_once(close)).map(|c| c.0);
            line.clear();
            if head.contains("t=\"inlineStr\"") {
                words(inner("<is>", "</is>").unwrap_or(""), &mut line);
            } else if let Some(v) = inner("<v>", "</v>") {
                if head.contains("t=\"s\"") { line += v.parse().ok().and_then(|n: usize| shared.get(n)).unwrap_or(&"") } else { push(v, &mut line) }
            }
            if !line.trim().is_empty() {
                *out += line.trim();
                out.push(' ');
            }
        }
        if out.len() > TAKEN {
            return;
        }
        if out.ends_with(' ') {
            out.pop();
            out.push('\n');
        }
    }
}

/// Open a file only to read what is in it. None for what is no usual file, and
/// for one that would have to be fetched first.
pub fn open(path: &str) -> Option<(File, Metadata)> {
    let f = os::files::open(path).ok()?;
    let m = f.metadata().ok()?;
    (m.is_file() && !os::files::away(&m)).then_some((f, m))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A zip as other programs write it, packed or not.
    pub fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut table) = (Vec::new(), Vec::new());
        for (i, (name, text)) in files.iter().enumerate() {
            let packed = i % 2 == 0;
            let data = if packed { sys::inflate::deflate(text.as_bytes()).split_off(2) } else { text.as_bytes().to_vec() };
            let at = out.len() as u32;
            let mut head = vec![20, 0, 0, 0, if packed { 8 } else { 0 }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((text.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&head);
            out.extend(name.as_bytes());
            out.extend(&data);
            table.extend(b"PK\x01\x02\x14\x00");
            table.extend(&head);
            table.extend([0; 10]);
            table.extend(at.to_le_bytes());
            table.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&table);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((table.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    fn taken(name: &str, b: &[u8]) -> Option<String> {
        let p = std::env::temp_dir().join(format!("zeph-text-{}-{name}", std::process::id()));
        std::fs::write(&p, b).unwrap();
        let t = take_out(Sort::of(name.rsplit('.').next().unwrap()).unwrap(), &mut File::open(&p).unwrap(), b.len() as u64, &|| false);
        std::fs::remove_file(&p).unwrap();
        t
    }

    #[test]
    fn words_come_out_of_documents() {
        let doc = "<?xml version=\"1.0\"?><w:document><w:body><w:p><w:r><w:t>Dear </w:t></w:r><w:r><w:t>Ada &amp; Co</w:t></w:r></w:p>\n  <w:p><w:t>The</w:t><w:tab/><w:t xml:space=\"preserve\">end</w:t><w:instrText>PAGE</w:instrText></w:p></w:body></w:document>";
        assert_eq!(taken("a.docx", &zip(&[("word/styles.xml", "<a>no</a>"), ("word/document.xml", doc)])).unwrap(), "Dear Ada & Co\nThe end\n\n");
        let open = "<office:text><text:h>Head</text:h><text:p>One<text:s/>two<text:line-break/>three</text:p></office:text>";
        assert_eq!(taken("a.odt", &zip(&[("content.xml", open)])).unwrap(), "Head\nOne two\nthree\n\n");
        let slide = |t: &str| format!("<p:sld><a:p><a:t>{t}</a:t></a:p></p:sld>");
        let (two, ten) = (slide("two"), slide("ten"));
        assert_eq!(taken("a.pptx", &zip(&[("ppt/slides/slide10.xml", &ten), ("ppt/slides/slide2.xml", &two)])).unwrap(), "two\n\nten\n\n");
        assert_eq!(taken("a.epub", &zip(&[("b/1.xhtml", "<head><style>p > a {}</style></head><p>A\nbook</p>")])).unwrap(), "A book\n\n");
        let sheet = "<sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>1</v></c><c r=\"B1\"><v>12.5</v></c></row><row><c r=\"A2\" t=\"inlineStr\"><is><t>in it</t></is></c><c r=\"B2\" s=\"1\"/></row></sheetData>";
        let shared = "<sst><si><t>Zero</t></si><si><r><t>Rent </t></r><r><t>May</t></r></si></sst>";
        assert_eq!(taken("a.xlsx", &zip(&[("xl/sharedStrings.xml", shared), ("xl/worksheets/sheet1.xml", sheet)])).unwrap(), "Rent May 12.5\nin it\n");
    }

    #[test]
    fn broken_documents_do_no_harm() {
        let whole = zip(&[("word/document.xml", "<w:p>some words that repeat, some words that repeat</w:p>"), ("xl/sharedStrings.xml", "<si>a</si>"), ("xl/worksheets/sheet1.xml", "<row><c t=\"s\"><v>0</v>")]);
        let mut n = 5u32;
        for i in 0..whole.len() {
            let mut b = whole.clone();
            for _ in 0..3 {
                n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let at = (n >> 8) as usize % b.len();
                b[at] = (n >> 3) as u8;
            }
            taken("b.docx", &b);
            taken("b.xlsx", &whole[..i]);
        }
        for x in ["<", "<a", "<!--", "<style>", "a<b>c</", "<c ", "&", "<c >"] {
            words(x, &mut String::new());
            cells(x, &[], &mut String::new());
        }
    }

    #[test]
    fn text_is_told_from_the_rest() {
        assert_eq!([Sort::of("rs"), Sort::of("md"), Sort::of("png"), Sort::of("zip"), Sort::of("pdf")], [Some(Sort::Plain), Some(Sort::Plain), None, None, Some(Sort::Pdf)]);
        let p = std::env::temp_dir().join(format!("zeph-plain-{}", std::process::id()));
        let path = dirs::text(&p);
        let said = |b: &[u8], sort: Sort| {
            std::fs::write(&p, b).unwrap();
            let (mut f, m) = open(&path).unwrap();
            let mut t = Vec::new();
            read(&path, sort, &mut f, &m, &mut t, &|| false).then(|| String::from_utf8(t).unwrap())
        };
        assert_eq!(said(b"just words", Sort::Perhaps).unwrap(), "just words");
        assert_eq!(said("x".repeat(5000).as_bytes(), Sort::Perhaps).unwrap().len(), 5000);
        assert_eq!(said(b"\x7fELF\0\0", Sort::Perhaps), None);
        assert_eq!(said(b"\xff\xfeh\0i\0", Sort::Perhaps).unwrap().trim_start_matches('\u{feff}'), "hi");
        assert_eq!(said(b"\xfe\xff\0h\0i", Sort::Plain).unwrap(), "hi");
        assert_eq!(said(b"1\n2\n3\n4\n5\n6 here\n7", Sort::Plain).unwrap().find("here"), Some(12));
        assert_eq!(near(&path, 12).unwrap(), "3\n4\n5\n6 here\n7");
        std::fs::write(&p, "word ".repeat(100) + "here").unwrap();
        assert!(near(&path, 500).unwrap().ends_with("word here") && near(&path, 500).unwrap().len() < 100 && near(&path, 9999).is_some());
        std::fs::remove_file(&p).unwrap();
        assert!(open(&path).is_none() && open(&dirs::text(&std::env::temp_dir())).is_none());
    }
}
