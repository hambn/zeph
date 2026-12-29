//! Pictures: what cameras write (EXIF), and what people and photo programs add
//! (XMP and IPTC).

use super::{Src, Tag, Tags, be16, be32, le16, le32, plain, wide};
use crate::net::markup::unescape;
use sys::inflate::zlib;

pub fn jpeg(s: &mut Src, t: &mut Tags) -> Option<()> {
    let mut at = 2;
    for _ in 0..200 {
        let h = s.get(at, 4)?.to_vec();
        if h[0] != 0xff {
            return None;
        }
        if h[1] == 0xff {
            at += 1;
            continue;
        }
        // The picture itself begins.
        if matches!(h[1], 0xda | 0xd9) {
            return Some(());
        }
        let len = be16(&h, 2)?.max(2) as usize - 2;
        if matches!(h[1], 0xe1 | 0xed | 0xfe) {
            let b = s.upto(at + 4, len).to_vec();
            if let Some(e) = b.strip_prefix(b"Exif\0\0") {
                tiff(&mut Src::of(e.to_vec()), t);
            } else if let Some(x) = b.strip_prefix(b"http://ns.adobe.com/xap/1.0/\0") {
                xmp(&String::from_utf8_lossy(x), t);
            } else if let Some(p) = b.strip_prefix(b"Photoshop 3.0\0") {
                photoshop(p, t);
            } else if h[1] == 0xfe {
                t.add(Tag::Note, &plain(&b));
            }
        }
        at += 4 + len as u64;
    }
    Some(())
}

pub fn png(s: &mut Src, t: &mut Tags) -> Option<()> {
    let mut at = 8;
    // Words are before the picture or after it, which may be in many pieces.
    for _ in 0..80 {
        let h = s.get(at, 8)?.to_vec();
        let len = be32(&h, 0)? as usize;
        let mut b = || s.upto(at + 8, if len < 1 << 20 { len } else { 0 }).to_vec();
        match &h[4..] {
            b"IEND" => return Some(()),
            b"eXIf" => _ = tiff(&mut Src::of(b()), t),
            b"tEXt" | b"zTXt" | b"iTXt" => _ = said(&h[4..], &b(), t),
            _ => {}
        }
        at += 12 + len as u64;
    }
    Some(())
}

/// A name, and what is said by it.
fn said(sort: &[u8], b: &[u8], t: &mut Tags) -> Option<()> {
    let i = b.iter().position(|c| *c == 0)?;
    let (name, b) = (plain(&b[..i]), &b[i + 1..]);
    let unpacked = |b: &[u8]| zlib(b, 1 << 20);
    let text = match sort {
        b"tEXt" => b.to_vec(),
        b"zTXt" => unpacked(b.get(1..)?)?,
        _ => {
            // The language, and the name in it.
            let mut p = b.get(2..)?.splitn(3, |c| *c == 0);
            let text = p.nth(2)?;
            if b[0] == 1 { unpacked(text)? } else { text.to_vec() }
        }
    };
    let text = String::from_utf8(text).unwrap_or_else(|e| e.as_bytes().iter().map(|c| *c as char).collect());
    match name.to_lowercase().as_str() {
        "xml:com.adobe.xmp" => xmp(&text, t),
        "title" => t.add(Tag::Title, &text),
        "author" | "artist" => t.add(Tag::Author, &text),
        "creation time" => t.taken(&text),
        "keywords" => t.add(Tag::Keywords, &text),
        // The last one is what pictures were made from by a program.
        "description" | "comment" | "subject" | "parameters" => t.add(Tag::Note, &text),
        _ => {}
    }
    Some(())
}

pub fn webp(s: &mut Src, t: &mut Tags) -> Option<()> {
    let mut at = 12;
    for _ in 0..80 {
        let h = s.get(at, 8)?.to_vec();
        let len = le32(&h, 4)? as u64;
        let mut b = || s.upto(at + 8, if len < 1 << 20 { len as usize } else { 0 }).to_vec();
        match &h[..4] {
            b"EXIF" => exif(b(), t),
            b"XMP " => xmp(&String::from_utf8_lossy(&b()), t),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Some(())
}

/// With or without the words before it.
pub fn exif(b: Vec<u8>, t: &mut Tags) {
    let from = b.windows(4).take(64).position(|w| w == b"II*\0" || w == b"MM\0*").unwrap_or(0);
    tiff(&mut Src::of(b[from.min(b.len())..].to_vec()), t);
}

// ---- EXIF --------------------------------------------------------------------

/// A table of numbered values, which is also how the raw files of most cameras
/// begin.
pub fn tiff(s: &mut Src, t: &mut Tags) -> Option<()> {
    let little = match s.get(0, 2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let first = s.get(4, 4)?.to_vec();
    let first = if little { le32(&first, 0)? } else { be32(&first, 0)? };
    let mut e = Exif { little, ..Exif::default() };
    e.table(s, first as u64, t);
    if let Some(more) = e.more {
        e.table(s, more as u64, t);
    }
    e.camera.iter().for_each(|m| t.camera(&e.make, m));
    e.taken.or(e.changed).iter().for_each(|d| t.taken(d));
    Some(())
}

#[derive(Default)]
struct Exif {
    little: bool,
    make: String,
    camera: Option<String>,
    taken: Option<String>,
    /// Programs change this one.
    changed: Option<String>,
    /// Where the second table is.
    more: Option<u32>,
}

impl Exif {
    fn n16(&self, b: &[u8], i: usize) -> Option<u16> {
        if self.little { le16(b, i) } else { be16(b, i) }
    }

    fn n32(&self, b: &[u8], i: usize) -> Option<u32> {
        if self.little { le32(b, i) } else { be32(b, i) }
    }

    fn table(&mut self, s: &mut Src, at: u64, t: &mut Tags) -> Option<()> {
        let count = self.n16(s.get(at, 2)?, 0)? as usize;
        let all = s.upto(at + 2, count.min(500) * 12).to_vec();
        for e in all.chunks_exact(12) {
            let (id, sort, n) = (self.n16(e, 0)?, self.n16(e, 2)?, self.n32(e, 4)? as usize);
            if id == 0x8769 {
                self.more = self.n32(e, 8);
                continue;
            }
            // Only the kinds that hold text.
            let known = matches!(id, 0x10e | 0x10f | 0x110 | 0x132 | 0x13b | 0x2bc | 0x83bb | 0x9003 | 0x9286 | 0x9c9b..=0x9c9f | 0xa434);
            if !known || n == 0 || n > 256 << 10 {
                continue;
            }
            let len = n * if matches!(sort, 4 | 9) { 4 } else { 1 };
            let b = if len <= 4 { e[8..8 + len].to_vec() } else { s.upto(self.n32(e, 8)? as u64, len).to_vec() };
            let text = plain(&b);
            match id {
                0x10e => t.add(Tag::Note, &text),
                0x10f => self.make = text,
                0x110 => self.camera = Some(text).filter(|x| !x.trim().is_empty()),
                0x132 => self.changed = Some(text),
                0x13b => t.add(Tag::Author, &text),
                0x2bc => xmp(&String::from_utf8_lossy(&b), t),
                0x83bb => iptc(&b, t),
                0x9003 => self.taken = Some(text),
                0x9286 => self.note(&b, t),
                // From Windows, in its own letters.
                0x9c9b => t.add(Tag::Title, &wide(&b, true)),
                0x9c9d => t.add(Tag::Author, &wide(&b, true)),
                0x9c9e => t.add(Tag::Keywords, &wide(&b, true).replace(';', ", ")),
                0x9c9c | 0x9c9f => t.add(Tag::Note, &wide(&b, true)),
                0xa434 => t.add(Tag::Lens, &text),
                _ => {}
            }
        }
        Some(())
    }

    /// How it is written stands before it. Some cameras keep numbers there.
    fn note(&self, b: &[u8], t: &mut Tags) {
        let Some((how, b)) = b.split_at_checked(8) else { return };
        let text = if how.starts_with(b"UNICODE") { wide(b, self.little) } else { plain(b) };
        if !text.contains(|c: char| c.is_control() && !c.is_whitespace()) {
            t.add(Tag::Note, &text);
        }
    }
}

// ---- XMP and IPTC --------------------------------------------------------------

/// Names in it, and what they stand for here.
const XMP: [(&str, Tag); 16] = [
    ("dc:title", Tag::Title),
    ("dc:creator", Tag::Author),
    ("Iptc4xmpExt:PersonInImage", Tag::People),
    ("MPReg:PersonDisplayName", Tag::People),
    ("mwg-rs:Name", Tag::People),
    ("Iptc4xmpCore:Location", Tag::Place),
    ("photoshop:City", Tag::Place),
    ("photoshop:State", Tag::Place),
    ("photoshop:Country", Tag::Place),
    ("dc:subject", Tag::Keywords),
    ("digiKam:TagsList", Tag::Keywords),
    ("pdf:Keywords", Tag::Keywords),
    ("photoshop:Headline", Tag::Subject),
    ("dc:description", Tag::Note),
    ("exif:UserComment", Tag::Note),
    ("tiff:ImageDescription", Tag::Note),
];

/// Written as an element, with a list in it or not, or as an attribute.
pub fn xmp(x: &str, t: &mut Tags) {
    for (name, tag) in XMP {
        let mut rest = x;
        let mut found: Vec<String> = Vec::new();
        for _ in 0..40 {
            let Some(i) = rest.find(name) else { break };
            let before = rest[..i].bytes().next_back();
            rest = &rest[i + name.len()..];
            if before == Some(b'<') && rest.starts_with(['>', ' ']) {
                let inner = rest.split_once('>').map_or("", |r| r.1);
                let inner = &inner[..inner.find(&format!("</{name}>")).unwrap_or(0)];
                found.extend(inner.split('<').map(|p| p.split_once('>').map_or(p, |p| p.1).trim()).filter(|p| !p.is_empty()).map(unescape));
            } else if let Some(v) = rest.strip_prefix("=\"").and_then(|r| r.split_once('"')) {
                found.push(unescape(v.0));
            }
        }
        // Each keyword would take the room of a tag.
        if tag == Tag::Keywords {
            found = vec![found.join(", ").replace('/', " ")];
        }
        found.iter().for_each(|f| t.add(tag, f));
    }
}

fn photoshop(b: &[u8], t: &mut Tags) -> Option<()> {
    let mut at = 0;
    while b.get(at..at + 4)? == b"8BIM" {
        let id = be16(b, at + 4)?;
        let name = *b.get(at + 6)? as usize + 1;
        let from = at + 6 + name + (name & 1);
        let len = be32(b, from)? as usize;
        let inner = b.get(from + 4..(from + 4).checked_add(len)?)?;
        if id == 0x404 {
            iptc(inner, t);
        }
        at = from + 4 + len + (len & 1);
    }
    Some(())
}

fn iptc(b: &[u8], t: &mut Tags) {
    let (mut at, mut words) = (0, Vec::new());
    while let (Some([0x1c, 2, id]), Some(len)) = (b.get(at..at + 3), be16(b, at + 3)) {
        let Some(v) = b.get(at + 5..at + 5 + len as usize) else { break };
        at += 5 + len as usize;
        let v = plain(v);
        match id {
            5 => t.add(Tag::Title, &v),
            25 => words.push(v),
            80 => t.add(Tag::Author, &v),
            90 | 92 | 95 | 101 => t.add(Tag::Place, &v),
            105 => t.add(Tag::Subject, &v),
            120 => t.add(Tag::Note, &v),
            _ => {}
        }
    }
    t.add(Tag::Keywords, &words.join(", "));
}
