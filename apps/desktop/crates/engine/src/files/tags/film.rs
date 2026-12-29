//! Films, and what else is kept in the same way: M4A, HEIC and AVIF.

use super::sound::{genre, named};
use super::{Src, Tag, Tags, be16, be32, be64, image};
use crate::time::Date;

// ---- MP4 ---------------------------------------------------------------------

/// The boxes in a piece of a file: what they are called, and where what is in
/// them begins and ends.
fn boxes(s: &mut Src, mut at: u64, end: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut v = Vec::new();
    while at + 8 <= end && v.len() < 300 {
        let Some(h) = s.get(at, 8).map(<[u8]>::to_vec) else { break };
        let name = [h[4], h[5], h[6], h[7]];
        let (head, len) = match be32(&h, 0) {
            Some(1) => (16, s.get(at + 8, 8).and_then(|b| be64(b, 0)).unwrap_or(0)),
            Some(0) => (8, end - at),
            n => (8, n.unwrap_or(0) as u64),
        };
        let Some(to) = at.checked_add(len).filter(|to| len >= head && *to <= end) else { break };
        v.push((name, at + head, to));
        at = to;
    }
    v
}

pub fn mp4(s: &mut Src, t: &mut Tags) -> Option<()> {
    let brand = s.get(8, 4)?.to_vec();
    let len = s.len;
    let music = brand.starts_with(b"M4A") || brand.starts_with(b"M4B");
    for (name, from, to) in boxes(s, 0, len) {
        match &name {
            b"meta" => _ = picture(s, from + 4, to, t),
            b"moov" => {
                for (name, from, to) in boxes(s, from, to) {
                    match &name {
                        b"udta" => user(s, from, to, t),
                        b"meta" => meta(s, from, to, t),
                        b"mvhd" if !music => made(s, from, t),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Some(())
}

/// When it was filmed, in seconds since 1904. Programs that change a film
/// often leave nothing there.
fn made(s: &mut Src, at: u64, t: &mut Tags) {
    let Some(b) = s.get(at, 12) else { return };
    let secs = if b[0] == 1 { be64(b, 4) } else { be32(b, 4).map(u64::from) };
    let days = secs.unwrap_or(0) / 86400;
    // Clocks that were never set say 1970, or the year they were built.
    if (31_000..110_000).contains(&days) {
        let d = Date::from_days(days as i64 - 24107);
        t.taken(&format!("{}-{}-{}", d.year, d.month, d.day));
    }
}

fn user(s: &mut Src, from: u64, to: u64, t: &mut Tags) {
    let (mut make, mut model) = (String::new(), String::new());
    for (name, from, to) in boxes(s, from, to) {
        if &name == b"meta" {
            meta(s, from, to, t);
            continue;
        }
        if name[0] != 0xa9 {
            continue;
        }
        // Its length, the language, and the text.
        let text = |s: &mut Src| {
            let b = s.upto(from, (to - from).min(2000) as usize);
            let n = be16(b, 0)? as usize;
            Some(super::plain(b.get(4..4 + n)?))
        };
        let Some(text) = text(s) else { continue };
        match &name[1..] {
            b"mak" => make = text,
            b"mod" => model = text,
            _ => one(&name, &text, t),
        }
    }
    if !model.is_empty() {
        t.camera(&make, &model);
    }
}

/// A list of names and values, or of numbers that stand for names.
fn meta(s: &mut Src, from: u64, to: u64, t: &mut Tags) {
    // Four bytes come first, but not in what Apple's cameras write.
    let plain = s.get(from + 4, 4).is_some_and(|n| n == b"hdlr");
    let all = boxes(s, if plain { from } else { from + 4 }, to);
    let mut keys = Vec::new();
    if let Some((_, from, to)) = all.iter().find(|b| &b.0 == b"keys") {
        keys = boxes(s, from + 8, *to).into_iter().map(|(_, from, to)| super::plain(s.upto(from, (to - from).min(200) as usize))).collect();
    }
    let Some((_, from, to)) = all.into_iter().find(|b| &b.0 == b"ilst") else { return };
    let (mut make, mut model) = (String::new(), String::new());
    for (name, from, to) in boxes(s, from, to) {
        let Some((_, from, to)) = boxes(s, from, to).into_iter().find(|b| &b.0 == b"data") else { continue };
        let b = s.upto(from, (to - from).min(4000) as usize).to_vec();
        let Some(v) = b.get(8..) else { continue };
        if &name == b"gnre" {
            be16(v, 0).and_then(|n| genre((n as usize).checked_sub(1)?)).iter().for_each(|g| t.add(Tag::Genre, g));
            continue;
        }
        // Others are numbers and pictures.
        if be32(&b, 0) != Some(1) {
            continue;
        }
        let text = String::from_utf8_lossy(v);
        let key = be32(&name, 0).and_then(|n| keys.get((n as usize).checked_sub(1)?)).map(|k| k.rsplit('.').next().unwrap_or(k));
        match key {
            Some("make") => make = text.into(),
            Some("model") => model = text.into(),
            Some("creationdate") => {
                // Better than the other one: it is by the clock of the place.
                t.0.retain(|x| x.0 != Tag::Taken);
                t.taken(&text);
            }
            Some(k) => named(k, &text, t),
            None => one(&name, &text, t),
        }
    }
    if !model.is_empty() {
        t.camera(&make, &model);
    }
}

fn one(name: &[u8; 4], text: &str, t: &mut Tags) {
    let name = match name {
        b"\xa9nam" => "TITLE",
        b"\xa9ART" | b"aART" | b"\xa9wrt" | b"\xa9dir" => "ARTIST",
        b"\xa9alb" | b"tvsh" => "ALBUM",
        b"\xa9day" => "DATE",
        b"\xa9gen" => "GENRE",
        b"\xa9grp" => "GROUPING",
        b"keyw" => "KEYWORDS",
        b"\xa9cmt" | b"desc" | b"\xa9des" => "COMMENT",
        _ => return,
    };
    named(name, text, t);
}

/// A photo of a telephone: what it says about itself is a part of the file,
/// and where that is stands in a table.
fn picture(s: &mut Src, from: u64, to: u64, t: &mut Tags) -> Option<()> {
    let all = boxes(s, from, to);
    let place = |name: &[u8; 4]| all.iter().find(|b| &b.0 == name).copied();
    let (_, from, to) = place(b"iinf")?;
    let wide = s.get(from, 1)?[0] > 0;
    let (mut camera, mut words) = (None, None);
    for (name, from, to) in boxes(s, from + if wide { 8 } else { 6 }, to) {
        let b = s.upto(from, (to - from).min(100) as usize);
        let id = match (&name, b.first()) {
            (b"infe", Some(2)) => (be16(b, 4)? as u32, 8),
            (b"infe", Some(3)) => (be32(b, 4)?, 10),
            _ => continue,
        };
        match b.get(id.1..id.1 + 4) {
            Some(b"Exif") => camera = Some(id.0),
            Some(b"mime") if b.windows(7).any(|w| w == b"rdf+xml") => words = Some(id.0),
            _ => {}
        }
    }
    let (_, from, to) = place(b"iloc")?;
    let b = s.upto(from, (to - from).min(256 << 10) as usize).to_vec();
    let version = *b.first()?;
    let (sizes, more) = (*b.get(4)?, *b.get(5)?);
    let (long, len, base) = ((sizes >> 4) as usize, (sizes & 15) as usize, (more >> 4) as usize);
    let index = if version > 0 { (more & 15) as usize } else { 0 };
    let mut at = 6;
    let mut number = |n: usize| {
        let v = b.get(at..at + n)?.iter().fold(0u64, |v, c| v << 8 | *c as u64);
        at += n;
        Some(v)
    };
    let id = if version < 2 { 2 } else { 4 };
    for _ in 0..number(id)? {
        let id = number(id)? as u32;
        // Counted from the beginning of the file, but for a few.
        let how = if version > 0 { number(2)? & 15 } else { 0 };
        number(2)?;
        let base = number(base)?;
        for i in 0..number(2)? {
            number(index)?;
            let (from, n) = (base.checked_add(number(long)?)?, number(len)?);
            if i > 0 || how != 0 || n > 1 << 20 {
                continue;
            }
            if camera == Some(id) {
                image::exif(s.upto(from, n as usize).to_vec(), t);
            } else if words == Some(id) {
                image::xmp(&String::from_utf8_lossy(s.upto(from, n as usize)), t);
            }
        }
    }
    Some(())
}

// ---- MKV and WebM --------------------------------------------------------------

/// A number whose first bits say how long it is. With them for names, without
/// for lengths.
fn number(b: &[u8], name: bool) -> Option<(u64, usize)> {
    let first = *b.first()?;
    let n = first.leading_zeros() as usize + 1;
    if n > 8 {
        return None;
    }
    let start = if name { first as u64 } else { first as u64 & ((1 << (8 - n)) - 1) };
    Some((b.get(1..n)?.iter().fold(start, |v, c| v << 8 | *c as u64), n))
}

/// What begins there: its name, and where what is in it begins and ends.
fn element(s: &mut Src, at: u64, end: u64) -> Option<(u64, u64, u64)> {
    let b = s.upto(at, 12);
    let (name, n) = number(b, true)?;
    let (len, m) = number(b.get(n..)?, false)?;
    let from = at + (n + m) as u64;
    // One that is still being written has no length.
    let to = if len == (1 << (7 * m)) - 1 { end } else { from.checked_add(len)? };
    Some((name, from, to))
}

fn inner(s: &mut Src, mut at: u64, end: u64, f: &mut dyn FnMut(&mut Src, u64, u64, u64)) {
    for _ in 0..400 {
        if at >= end {
            return;
        }
        let Some((name, from, to)) = element(s, at, end).filter(|e| e.2 <= end && e.2 > at) else { return };
        f(s, name, from, to);
        at = to;
    }
}

fn text(s: &mut Src, from: u64, to: u64) -> String {
    String::from_utf8_lossy(s.upto(from, (to - from).min(4000) as usize)).trim_end_matches('\0').to_string()
}

const TAGS: u64 = 0x1254_c367;

pub fn mkv(s: &mut Src, t: &mut Tags) -> Option<()> {
    let len = s.len;
    let (_, _, after) = element(s, 0, len)?;
    let (_, start, end) = element(s, after, len).filter(|e| e.0 == 0x1853_8067)?;
    let end = end.min(len);
    let (mut at, mut told, mut seen) = (start, None, false);
    for _ in 0..40 {
        let Some((name, from, to)) = element(s, at, end) else { break };
        match name {
            // Where the others are.
            0x114d_9b74 => inner(s, from, to.min(end), &mut |s, _, from, to| {
                let (mut what, mut place) = (0, 0);
                inner(s, from, to, &mut |s, name, from, to| {
                    let v = s.upto(from, (to - from).min(8) as usize).iter().fold(0, |v, c| v << 8 | *c as u64);
                    match name {
                        0x53ab => what = v,
                        0x53ac => place = v,
                        _ => {}
                    }
                });
                if what == TAGS {
                    told = start.checked_add(place);
                }
            }),
            0x1549_a966 => inner(s, from, to.min(end), &mut |s, name, from, to| {
                if name == 0x7ba9 {
                    t.add(Tag::Title, &text(s, from, to));
                }
            }),
            TAGS => {
                seen = true;
                list(s, from, to.min(end), t);
            }
            // The film itself.
            0x1f43_b675 => break,
            _ => {}
        }
        if to <= at || to >= end {
            break;
        }
        at = to;
    }
    if !seen && let Some((TAGS, from, to)) = told.and_then(|at| element(s, at, end)) {
        list(s, from, to.min(end), t);
    }
    Some(())
}

fn list(s: &mut Src, from: u64, to: u64, t: &mut Tags) {
    inner(s, from, to, &mut |s, name, from, to| {
        if name != 0x7373 {
            return;
        }
        inner(s, from, to, &mut |s, name, from, to| {
            if name != 0x67c8 {
                return;
            }
            let (mut key, mut value) = (String::new(), String::new());
            inner(s, from, to, &mut |s, name, from, to| match name {
                0x45a3 => key = text(s, from, to),
                0x4487 => value = text(s, from, to),
                _ => {}
            });
            named(&key, &value, t);
        });
    });
}
