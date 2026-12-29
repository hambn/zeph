//! Documents: PDF, those of Word, Excel, PowerPoint and LibreOffice, and books.

use super::super::pdf;
use super::super::text::Zip;
use super::{Src, Tag, Tags, le16, le32, plain, wide};
use crate::net::markup::unescape;

pub fn pdf(s: &mut Src, t: &mut Tags) -> Option<()> {
    let len = s.len;
    let v = pdf::info(&mut |at, n| s.upto(at, n).to_vec(), len)?;
    for (name, text) in v {
        let text = match text.get(..2) {
            Some([0xfe, 0xff]) => wide(&text[2..], false),
            Some([0xff, 0xfe]) => wide(&text[2..], true),
            _ => plain(text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text)),
        };
        match name.as_str() {
            // The program put its own name before that of the file.
            "Title" => t.add(Tag::Title, text.trim_start_matches("Microsoft Word - ").trim_start_matches("Microsoft PowerPoint - ").trim_start_matches("Microsoft Excel - ")),
            "Author" => t.add(Tag::Author, &text),
            "Subject" => t.add(Tag::Subject, &text),
            "Keywords" => t.add(Tag::Keywords, &text),
            _ => {}
        }
    }
    Some(())
}

/// Everything that has this name, whatever is before the colon.
fn all(x: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = x;
    while let Some(i) = rest.find('<').filter(|_| out.len() < 20) {
        rest = &rest[i + 1..];
        let Some((head, after)) = rest.split_once('>') else { break };
        let tag = head.split([' ', '\n', '\t', '\r']).next().unwrap_or("");
        if tag.rsplit(':').next() == Some(name) && !head.ends_with('/') && !tag.starts_with('/') {
            out.push(unescape(after.split('<').next().unwrap_or("")));
        }
        rest = after;
    }
    out
}

pub fn zip(s: &mut Src, t: &mut Tags) -> Option<()> {
    let len = s.len;
    let mut z = Zip::open(s.file.as_deref_mut()?, len)?;
    let small = |z: &mut Zip, name: &str| if z.size(name)? < 1 << 20 { z.read(name) } else { None };
    if let Some(x) = small(&mut z, "docProps/core.xml").or_else(|| small(&mut z, "meta.xml")) {
        said(&x, t);
        return Some(());
    }
    let book = z.names().find(|n| n.ends_with(".opf"))?.to_string();
    let x = small(&mut z, &book)?;
    said(&x, t);
    // Which series it is of, as Calibre writes it.
    let series = x.split("<meta ").find(|m| m.contains("\"calibre:series\""))?.split_once("content=\"")?.1.split('"').next()?;
    t.add(Tag::Album, &unescape(series));
    Some(())
}

fn said(x: &str, t: &mut Tags) {
    for (name, tag) in [("title", Tag::Title), ("initial-creator", Tag::Author), ("creator", Tag::Author), ("lastModifiedBy", Tag::Author), ("subject", Tag::Subject), ("category", Tag::Subject), ("publisher", Tag::Subject)] {
        all(x, name).iter().for_each(|v| t.add(tag, v));
    }
    t.add(Tag::Keywords, &[all(x, "keywords"), all(x, "keyword")].concat().join(", "));
    all(x, "description").iter().for_each(|v| t.add(Tag::Note, &crate::net::markup::plain(v)));
}

// ---- Word, Excel and PowerPoint before 2007 --------------------------------------

/// A small file system in a file. What a document says about itself is one of
/// the files in it.
pub fn old_office(s: &mut Src, t: &mut Tags) -> Option<()> {
    let head = s.get(0, 512)?.to_vec();
    let (size, small) = (1u64 << le16(&head, 30)?.clamp(7, 14), 1u64 << le16(&head, 32)?.clamp(4, 10));
    let place = |n: u32| (n as u64 + 1) * size;
    // Which piece comes after another.
    let next = |s: &mut Src, n: u32| {
        let per = size as u32 / 4;
        // Those of very large files have their table elsewhere.
        let table = le32(&head, 76 + (n / per) as usize * 4).filter(|_| n / per < 109)?;
        s.le32(place(table) + (n % per) as u64 * 4).filter(|n| *n < 0xffff_fff0)
    };
    let chain = |s: &mut Src, first: u32, most: u64| {
        let (mut out, mut at) = (Vec::new(), Some(first).filter(|n| *n < 0xffff_fff0));
        while let Some(n) = at.filter(|_| (out.len() as u64) < most) {
            out.extend_from_slice(s.get(place(n), size as usize)?);
            at = next(s, n);
        }
        Some(out)
    };
    let list = chain(s, le32(&head, 48)?, 256 << 10)?;
    let name: Vec<u8> = "\u{5}SummaryInformation".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let e = list.chunks_exact(128).find(|e| e.starts_with(&name))?;
    let (first, len) = (le32(e, 116)?, le32(e, 120)?.min(64 << 10) as u64);
    let b = if len >= le32(&head, 56)? as u64 {
        chain(s, first, len)?
    } else {
        // Small ones are together in one, which has a table of its own.
        let table = chain(s, le32(&head, 60)?, 256 << 10)?;
        let all = chain(s, le32(&list, 116)?, 1 << 20)?;
        let (mut out, mut at) = (Vec::new(), first);
        while at < 0xffff_fff0 && (out.len() as u64) < len {
            let from = (at as u64 * small) as usize;
            out.extend_from_slice(all.get(from..from + small as usize)?);
            at = le32(&table, at as usize * 4)?;
        }
        out
    };
    let from = le32(&b, 44)? as usize;
    for i in 0..(le32(&b, from.checked_add(4)?)? as usize).min(60) {
        let (id, at) = (le32(&b, from + 8 + i * 8)?, from + le32(&b, from + 12 + i * 8)? as usize);
        let tag = match id {
            2 => Tag::Title,
            3 => Tag::Subject,
            4 | 8 => Tag::Author,
            5 => Tag::Keywords,
            6 => Tag::Note,
            _ => continue,
        };
        let n = le32(&b, at + 4)? as usize;
        match le32(&b, at)? {
            0x1e => t.add(tag, &plain(b.get(at + 8..(at + 8).checked_add(n)?)?)),
            0x1f => t.add(tag, &wide(b.get(at + 8..(at + 8).checked_add(n.checked_mul(2)?)?)?, true)),
            _ => {}
        }
    }
    Some(())
}
