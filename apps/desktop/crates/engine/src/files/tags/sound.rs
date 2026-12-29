//! Music: MP3, FLAC, Ogg, WAV, AIFF and WMA.

use super::{Src, Tag, Tags, be32, le16, le32, plain, wide};

pub fn read(s: &mut Src, t: &mut Tags) -> Option<()> {
    let head = s.upto(0, 16).to_vec();
    let mut at = 0;
    if head.starts_with(b"ID3") {
        at = id3(s, 0, t).unwrap_or(0);
    }
    if head.starts_with(b"RIFF") {
        riff(s, t);
    } else if head.starts_with(b"FORM") {
        aiff(s, t);
    } else if head.starts_with(&ASF) {
        asf(s, t);
    } else if s.upto(at, 4) == b"fLaC" {
        flac(s, at + 4, t);
    } else if s.upto(at, 4) == b"OggS" {
        ogg(s, at, t);
    }
    if !t.any() {
        old_id3(s, t);
    }
    Some(())
}

/// The sorts of music that old files give as a number.
const GENRES: &str = "Blues,Classic Rock,Country,Dance,Disco,Funk,Grunge,Hip-Hop,Jazz,Metal,New Age,Oldies,Other,Pop,R&B,Rap,Reggae,Rock,Techno,Industrial,Alternative,Ska,Death Metal,Pranks,Soundtrack,Euro-Techno,Ambient,Trip-Hop,Vocal,Jazz+Funk,Fusion,Trance,Classical,Instrumental,Acid,House,Game,Sound Clip,Gospel,Noise,Alternative Rock,Bass,Soul,Punk,Space,Meditative,Instrumental Pop,Instrumental Rock,Ethnic,Gothic,Darkwave,Techno-Industrial,Electronic,Pop-Folk,Eurodance,Dream,Southern Rock,Comedy,Cult,Gangsta,Top 40,Christian Rap,Pop/Funk,Jungle,Native American,Cabaret,New Wave,Psychedelic,Rave,Showtunes,Trailer,Lo-Fi,Tribal,Acid Punk,Acid Jazz,Polka,Retro,Musical,Rock & Roll,Hard Rock";

pub fn genre(n: usize) -> Option<&'static str> {
    GENRES.split(',').nth(n).filter(|g| *g != "Other")
}

/// "Rock", "17", "(17)" and "(17)Rock".
fn genres(t: &mut Tags, text: &str) {
    let inner = text.trim().trim_start_matches('(');
    let digits = inner.len() - inner.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = inner[digits..].trim_start_matches(')');
    match inner[..digits].parse().ok().filter(|_| rest.is_empty()) {
        Some(n) => _ = genre(n).map(|g| t.add(Tag::Genre, g)),
        None => t.add(Tag::Genre, if digits > 0 && inner.len() < text.len() { rest } else { text }),
    }
}

// ---- ID3 ---------------------------------------------------------------------

/// Seven bits in each byte.
fn seven(b: &[u8]) -> Option<u32> {
    b.iter().try_fold(0, |n, c| (*c < 128).then_some(n << 7 | *c as u32))
}

/// Without the zeros that keep it from looking like sound.
fn joined(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    for (i, c) in b.iter().enumerate() {
        if *c != 0 || i == 0 || b[i - 1] != 0xff {
            out.push(*c);
        }
    }
    out
}

/// The tags of an MP3, which others hold as well. Gives where they end.
pub fn id3(s: &mut Src, at: u64, t: &mut Tags) -> Option<u64> {
    let head = s.get(at, 10).filter(|h| h.starts_with(b"ID3"))?.to_vec();
    let (version, flags, len) = (head[3], head[5], seven(&head[6..10])? as u64);
    let end = at + 10 + len;
    if version < 4 && flags & 0x80 != 0 {
        let b = joined(s.upto(at + 10, len.min(1 << 20) as usize));
        let len = b.len() as u64;
        frames(&mut Src::of(b), 0, len, version, flags, t);
    } else {
        frames(s, at + 10, end, version, flags, t);
    }
    Some(end)
}

fn frames(s: &mut Src, mut at: u64, end: u64, version: u8, flags: u8, t: &mut Tags) -> Option<()> {
    let (name, head) = if version == 2 { (3, 6) } else { (4, 10) };
    if version > 2 && flags & 0x40 != 0 {
        let more = s.get(at, 4)?.to_vec();
        at += if version == 4 { seven(&more)? as u64 } else { be32(&more, 0)? as u64 + 4 };
    }
    while at + head as u64 <= end {
        let h = s.get(at, head)?.to_vec();
        if !h[..name].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            break;
        }
        let mut len = match version {
            2 => (be32(&[0, h[3], h[4], h[5]], 0)?) as u64,
            4 => seven(&h[4..8]).unwrap_or(0) as u64,
            _ => be32(&h, 4)? as u64,
        };
        let old = be32(&h, 4).unwrap_or(0) as u64;
        if version == 4 && old > 127 {
            // Some programs count as before. The next one has to begin there.
            let next = |s: &mut Src, l: u64| at + 10 + l == end || s.get(at + 10 + l, 4).is_some_and(|n| n == [0; 4] || n.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
            if !next(s, len) && next(s, old) {
                len = old;
            }
        }
        let from = at + head as u64;
        at = from + len;
        let tag = match std::str::from_utf8(&h[..name]).unwrap_or("") {
            "TIT2" | "TT2" => Tag::Title,
            "TPE1" | "TP1" | "TPE2" | "TP2" | "TCOM" | "TCM" => Tag::Artist,
            "TALB" | "TAL" => Tag::Album,
            "TDRC" | "TYER" | "TYE" | "TDRL" | "TDOR" => Tag::Year,
            "TCON" | "TCO" => Tag::Genre,
            "TIT1" | "TT1" | "TIT3" | "TT3" => Tag::Subject,
            "COMM" | "COM" => Tag::Note,
            _ => continue,
        };
        // Packed or locked ones are rare, and never these.
        if at > end || len > 20_000 || version > 2 && h[9] & 0x0c != 0 {
            continue;
        }
        let Some(b) = s.get(from, len as usize).map(|b| if version == 4 && h[9] & 2 != 0 { joined(b.get(4..).unwrap_or(&[])) } else { b.to_vec() }) else { continue };
        let Some((sort, b)) = b.split_first() else { continue };
        if tag == Tag::Note {
            // The language, and what the note is about, are before it.
            let v = texts(*sort, b.get(3..).unwrap_or(&[]));
            if v.first().is_some_and(String::is_empty) {
                v.get(1).iter().for_each(|x| t.add(tag, x));
            }
            continue;
        }
        for x in texts(*sort, b) {
            match tag {
                Tag::Year => t.year(&x),
                Tag::Genre => genres(t, &x),
                _ => t.add(tag, &x),
            }
        }
    }
    Some(())
}

/// Several texts, in one of the four ways.
fn texts(sort: u8, b: &[u8]) -> Vec<String> {
    if sort != 1 && sort != 2 {
        return b.split(|c| *c == 0).map(plain).collect();
    }
    let mut out = Vec::new();
    let mut rest = b;
    let mut little = sort == 1;
    while !rest.is_empty() {
        let n = rest.chunks(2).position(|c| c == [0, 0]).map_or(rest.len(), |i| i * 2);
        let one = &rest[..n];
        rest = rest.get(n + 2..).unwrap_or(&[]);
        let one = match one.get(..2) {
            Some([0xff, 0xfe]) => {
                little = true;
                &one[2..]
            }
            Some([0xfe, 0xff]) => {
                little = false;
                &one[2..]
            }
            _ => one,
        };
        out.push(wide(one, little));
    }
    out
}

/// The oldest one: 128 bytes at the end.
fn old_id3(s: &mut Src, t: &mut Tags) -> Option<()> {
    let b = s.get(s.len.checked_sub(128)?, 128).filter(|b| b.starts_with(b"TAG"))?.to_vec();
    t.add(Tag::Title, &plain(&b[3..33]));
    t.add(Tag::Artist, &plain(&b[33..63]));
    t.add(Tag::Album, &plain(&b[63..93]));
    t.year(&plain(&b[93..97]));
    genre(b[127] as usize).map(|g| t.add(Tag::Genre, g))
}

// ---- FLAC and Ogg --------------------------------------------------------------

fn flac(s: &mut Src, mut at: u64, t: &mut Tags) -> Option<()> {
    loop {
        let h = be32(s.get(at, 4)?, 0)?;
        let len = (h & 0xff_ffff) as usize;
        if h >> 24 & 127 == 4 {
            comments(&s.upto(at + 4, len.min(256 << 10)).to_vec(), t);
        }
        if h >> 31 == 1 {
            return Some(());
        }
        at += 4 + len as u64;
    }
}

/// "ARTIST=Somebody", each with its length before it. What was cut off at the
/// end is a picture.
fn comments(b: &[u8], t: &mut Tags) -> Option<()> {
    let mut at = 4 + le32(b, 0)? as usize;
    let count = le32(b, at)?;
    at += 4;
    for _ in 0..count.min(500) {
        let len = le32(b, at)? as usize;
        let one = b.get(at + 4..(at + 4).checked_add(len)?)?;
        at += 4 + len;
        let Some(i) = one.iter().take(40).position(|c| *c == b'=') else { continue };
        named(&plain(&one[..i]), &plain(&one[i + 1..one.len().min(i + 4000)]), t);
    }
    Some(())
}

/// By the names that FLAC, Ogg and Matroska give them.
pub fn named(name: &str, text: &str, t: &mut Tags) {
    match name.to_ascii_uppercase().as_str() {
        "TITLE" => t.add(Tag::Title, text),
        "ARTIST" | "ALBUMARTIST" | "ALBUM ARTIST" | "ALBUM_ARTIST" | "PERFORMER" | "COMPOSER" | "DIRECTOR" | "LEAD_PERFORMER" => t.add(Tag::Artist, text),
        "ALBUM" => t.add(Tag::Album, text),
        "DATE" | "YEAR" | "ORIGINALDATE" | "DATE_RELEASED" | "DATE_RECORDED" => t.year(text),
        "GENRE" => genres(t, text),
        "GROUPING" | "SUBTITLE" | "SUBJECT" => t.add(Tag::Subject, text),
        "KEYWORDS" | "MOOD" => t.add(Tag::Keywords, text),
        "COMMENT" | "DESCRIPTION" | "SYNOPSIS" | "SUMMARY" => t.add(Tag::Note, text),
        _ => {}
    }
}

/// The second packet has them. It goes on over several pages when there is a
/// picture in it.
fn ogg(s: &mut Src, mut at: u64, t: &mut Tags) -> Option<()> {
    let (mut packet, mut before) = (Vec::new(), 0);
    'pages: for _ in 0..64 {
        let head = s.get(at, 27).filter(|h| h.starts_with(b"OggS"))?.to_vec();
        let table = s.get(at + 27, head[26] as usize)?.to_vec();
        at += 27 + table.len() as u64;
        for n in table {
            if before == 1 {
                packet.extend_from_slice(s.upto(at, n as usize));
            }
            at += n as u64;
            if n < 255 {
                before += 1;
                if before == 2 {
                    break 'pages;
                }
            }
        }
        if packet.len() > 256 << 10 {
            break;
        }
    }
    let b = packet.strip_prefix(b"\x03vorbis").or_else(|| packet.strip_prefix(b"OpusTags")).or_else(|| packet.get(4..).filter(|_| packet.first() == Some(&0x84)))?;
    comments(b, t)
}

// ---- WAV, AIFF and WMA ---------------------------------------------------------

/// Also of films that end in ".avi".
fn riff(s: &mut Src, t: &mut Tags) -> Option<()> {
    let mut at = 12;
    for _ in 0..200 {
        let h = s.get(at, 12)?.to_vec();
        let len = le32(&h, 4)? as u64;
        match &h[..4] {
            b"LIST" if &h[8..] == b"INFO" => info(&s.upto(at + 12, len.min(64 << 10) as usize).to_vec(), t),
            b"id3 " | b"ID3 " => _ = id3(s, at + 8, t),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Some(())
}

fn info(b: &[u8], t: &mut Tags) {
    let mut at = 0;
    while let (Some(name), Some(len)) = (b.get(at..at + 4), le32(b, at + 4)) {
        let len = len as usize;
        let Some(text) = b.get(at + 8..at + 8 + len) else { return };
        let text = plain(text);
        match name {
            b"INAM" => t.add(Tag::Title, &text),
            b"IART" => t.add(Tag::Artist, &text),
            b"IPRD" => t.add(Tag::Album, &text),
            b"ICRD" => t.year(&text),
            b"IGNR" => t.add(Tag::Genre, &text),
            b"ISBJ" => t.add(Tag::Subject, &text),
            b"IKEY" => t.add(Tag::Keywords, &text),
            b"ICMT" => t.add(Tag::Note, &text),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
}

fn aiff(s: &mut Src, t: &mut Tags) -> Option<()> {
    let mut at = 12;
    for _ in 0..200 {
        let h = s.get(at, 8)?.to_vec();
        let len = be32(&h, 4)? as u64;
        let mut text = |tag| t.add(tag, &plain(s.upto(at + 8, len.min(1000) as usize)));
        match &h[..4] {
            b"NAME" => text(Tag::Title),
            b"AUTH" => text(Tag::Artist),
            b"ANNO" => text(Tag::Note),
            b"ID3 " => _ = id3(s, at + 8, t),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Some(())
}

const ASF: [u8; 8] = [0x30, 0x26, 0xb2, 0x75, 0x8e, 0x66, 0xcf, 0x11];

fn asf(s: &mut Src, t: &mut Tags) -> Option<()> {
    let count = s.le32(24)?;
    let mut at = 30;
    for _ in 0..count.min(100) {
        let h = s.get(at, 24)?.to_vec();
        let len = le32(&h, 16)? as u64;
        if len < 24 {
            return None;
        }
        let b = s.upto(at + 24, if matches!(h[..4], [0x33, 0x26, 0xb2, 0x75] | [0x40, 0xa4, 0xd0, 0xd2]) { (len - 24).min(1 << 20) as usize } else { 0 }).to_vec();
        at += len;
        if h[0] == 0x33 {
            let mut from = 10;
            for (i, tag) in [Some(Tag::Title), Some(Tag::Artist), None, Some(Tag::Note)].into_iter().enumerate() {
                let n = le16(&b, i * 2)? as usize;
                let text = wide(b.get(from..from + n)?, true);
                from += n;
                tag.iter().for_each(|g| t.add(*g, &text));
            }
        } else if h[0] == 0x40 {
            words(&b, t);
        }
    }
    Some(())
}

fn words(b: &[u8], t: &mut Tags) -> Option<()> {
    let mut at = 2;
    for _ in 0..le16(b, 0)? {
        let n = le16(b, at)? as usize;
        let name = wide(b.get(at + 2..at + 2 + n)?, true);
        at += 2 + n;
        let (sort, n) = (le16(b, at)?, le16(b, at + 2)? as usize);
        let value = b.get(at + 4..at + 4 + n)?;
        at += 4 + n;
        if sort == 0 {
            let name = match name.as_str() {
                "WM/AlbumTitle" => "ALBUM",
                "WM/AlbumArtist" | "WM/Composer" | "WM/Director" => "ARTIST",
                "WM/Genre" => "GENRE",
                "WM/Year" => "YEAR",
                "WM/SubTitle" => "SUBTITLE",
                "WM/Category" => "KEYWORDS",
                _ => continue,
            };
            named(name, &wide(value, true), t);
        }
    }
    Some(())
}

