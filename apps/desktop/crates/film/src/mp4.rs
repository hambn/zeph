//! MP4 and MOV: one table for the whole film, or one before each piece of it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::{Info, MOST, Track};

/// No table of a film we show is longer.
const TABLE: u64 = 64 << 20;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().unwrap()))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().unwrap()))
}

/// The boxes in `b`, by name.
fn boxes(b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let kind = b.get(at + 4..at + 8)?.try_into().unwrap();
        let (mut head, mut len) = (8, u32_at(b, at)? as u64);
        match len {
            0 => len = (b.len() - at) as u64,
            1 => (head, len) = (16, u64_at(b, at + 8)?),
            _ => {}
        }
        if len < head as u64 {
            return None;
        }
        let end = at.saturating_add(usize::try_from(len).ok()?).min(b.len());
        let inside = b.get(at + head..end)?;
        at = end;
        Some((kind, inside))
    })
}

fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |b, name| boxes(b).find(|(k, _)| k == *name).map(|(_, b)| b))
}

/// A table of numbers as it is in the file.
#[derive(Default)]
struct Table(Vec<u8>);

impl Table {
    /// Without the bytes before the first entry.
    fn new(stbl: &[u8], name: &[u8; 4], skip: usize) -> Table {
        Table(find(stbl, &[name]).and_then(|b| b.get(skip..)).unwrap_or(&[]).to_vec())
    }

    fn get(&self, i: usize) -> Option<u32> {
        u32_at(&self.0, i.checked_mul(4)?)
    }
}

/// How often a value is repeated, one after another.
#[derive(Clone, Copy, Default)]
struct Run {
    entry: usize,
    left: u32,
    value: u32,
}

impl Run {
    fn next(&mut self, t: &Table) -> Option<u32> {
        while self.left == 0 {
            self.left = t.get(self.entry * 2)?;
            self.value = t.get(self.entry * 2 + 1)?;
            self.entry += 1;
        }
        self.left -= 1;
        Some(self.value)
    }
}

/// Where the next picture is.
#[derive(Clone, Copy, Default)]
struct Place {
    n: usize,
    time: i64,
    times: Run,
    shifts: Run,
    chunk: usize,
    /// How many of this chunk are left, and which entry says how many there are.
    left: u32,
    rule: usize,
    offset: u64,
}

struct Tables {
    times: Table,
    shifts: Table,
    sizes: Table,
    /// The size of all, if it is one.
    size: u32,
    count: usize,
    chunks: Table,
    offsets: Table,
    /// Offsets have eight bytes.
    wide: bool,
    keys: Table,
    at: Place,
}

/// One picture: where, how long, and when.
#[derive(Clone, Copy)]
struct Sample {
    offset: u64,
    size: u32,
    time: i64,
}

impl Tables {
    fn new(stbl: &[u8]) -> Tables {
        let sizes = find(stbl, &[b"stsz"]).unwrap_or(&[]);
        let wide = find(stbl, &[b"co64"]).is_some();
        Tables {
            times: Table::new(stbl, b"stts", 8),
            shifts: Table::new(stbl, b"ctts", 8),
            size: u32_at(sizes, 4).unwrap_or(0),
            count: u32_at(sizes, 8).unwrap_or(0) as usize,
            sizes: Table(sizes.get(12..).unwrap_or(&[]).to_vec()),
            chunks: Table::new(stbl, b"stsc", 8),
            offsets: Table::new(stbl, if wide { b"co64" } else { b"stco" }, 8),
            wide,
            keys: Table::new(stbl, b"stss", 8),
            at: Place::default(),
        }
    }

    fn next(&mut self) -> Option<Sample> {
        let p = &mut self.at;
        if p.n >= self.count {
            return None;
        }
        while p.left == 0 {
            // Entries hold until the first chunk of the next one.
            while self.chunks.get((p.rule + 1) * 3).is_some_and(|first| first as usize <= p.chunk + 1) {
                p.rule += 1;
            }
            p.left = self.chunks.get(p.rule * 3 + 1)?;
            p.offset = if self.wide { u64_at(&self.offsets.0, p.chunk * 8)? } else { self.offsets.get(p.chunk)? as u64 };
            p.chunk += 1;
        }
        p.left -= 1;
        let size = if self.size > 0 { self.size } else { self.sizes.get(p.n)? };
        let shift = p.shifts.next(&self.shifts).unwrap_or(0) as i32 as i64;
        let s = Sample { offset: p.offset, size, time: p.time.wrapping_add(shift) };
        p.time = p.time.wrapping_add(p.times.next(&self.times).unwrap_or(0) as i64);
        p.offset = p.offset.wrapping_add(size as u64);
        p.n += 1;
        Some(s)
    }

    /// The last picture before `time` that needs no other.
    fn seek(&mut self, time: i64) {
        let mut key = 0;
        self.at = Place::default();
        let mut best = self.at;
        loop {
            let before = self.at;
            while self.keys.get(key).is_some_and(|k| (k as usize) < before.n + 1) {
                key += 1;
            }
            let is = self.keys.0.is_empty() || self.keys.get(key) == Some(before.n as u32 + 1);
            let Some(s) = self.next() else { break };
            if is {
                if s.time > time {
                    break;
                }
                best = before;
            }
        }
        self.at = best;
    }
}

/// A film in pieces, each with its own table.
struct Pieces {
    track: u32,
    usual: [u32; 2],
    /// Where the pieces are, when they begin, and when their first picture is seen.
    all: Vec<(u64, i64, i64)>,
    /// When the last one ends.
    end: i64,
    next: usize,
    /// Those of this piece, the last first.
    samples: Vec<Sample>,
}

impl Pieces {
    /// Looks at every piece, but only for when it begins.
    fn new(f: &mut File, moov: &[u8], track: u32) -> Option<Pieces> {
        let trex = boxes(find(moov, &[b"mvex"])?).find(|(k, b)| k == b"trex" && u32_at(b, 4) == Some(track))?.1;
        let mut p = Pieces { track, usual: [u32_at(trex, 12)?, u32_at(trex, 16)?], all: Vec::new(), end: 0, next: 0, samples: Vec::new() };
        let mut at = 0;
        let mut time = 0;
        while let Some((kind, from, end)) = top(f, at) {
            if &kind == b"moof"
                && end - from <= TABLE
                && let Some((begins, ends)) = p.read(f, from, end, time)
            {
                p.all.push((at, begins, p.samples.last().map_or(begins, |s| s.time)));
                time = ends;
            }
            at = end;
        }
        p.samples.clear();
        p.end = time;
        (!p.all.is_empty()).then_some(p)
    }

    /// The table of one piece. Gives when it begins and ends.
    fn read(&mut self, f: &mut File, from: u64, end: u64, time: i64) -> Option<(i64, i64)> {
        let mut b = vec![0; (end - from) as usize];
        f.seek(SeekFrom::Start(from)).ok()?;
        f.read_exact(&mut b).ok()?;
        self.samples.clear();
        let mut found = None;
        for (_, traf) in boxes(&b).filter(|(k, _)| k == b"traf") {
            let head = find(traf, &[b"tfhd"])?;
            if u32_at(head, 4)? != self.track {
                continue;
            }
            let flags = u32_at(head, 0)?;
            let mut at = 8;
            let mut take = |bit: u32, n: usize| {
                let has = flags & bit != 0;
                let v = if n == 8 { u64_at(head, at) } else { u32_at(head, at).map(u64::from) };
                at += if has { n } else { 0 };
                v.filter(|_| has)
            };
            // Counted from the start of the piece, unless it says otherwise.
            let base = take(1, 8).unwrap_or(from.saturating_sub(8));
            take(2, 4);
            let long = take(8, 4).unwrap_or(self.usual[0] as u64) as i64;
            let usual = take(16, 4).unwrap_or(self.usual[1] as u64) as u32;
            let mut now = match find(traf, &[b"tfdt"]) {
                Some(t) if t.first() == Some(&1) => u64_at(t, 4)? as i64,
                Some(t) => u32_at(t, 4)? as i64,
                None => time,
            };
            let begins = now;
            let mut offset = base;
            for (_, run) in boxes(traf).filter(|(k, _)| k == b"trun") {
                let flags = u32_at(run, 0)?;
                let mut at = 8;
                if flags & 1 != 0 {
                    offset = base.wrapping_add_signed(u32_at(run, at)? as i32 as i64);
                    at += 4;
                }
                if flags & 4 != 0 {
                    at += 4;
                }
                for _ in 0..u32_at(run, 4)? {
                    let mut take = |bit: u32| {
                        if flags & bit == 0 {
                            return Some(None);
                        }
                        at += 4;
                        u32_at(run, at - 4).map(Some)
                    };
                    let (long, size) = (take(0x100)?.map_or(long, |v| v as i64), take(0x200)?.unwrap_or(usual));
                    take(0x400)?;
                    let shift = take(0x800)?.unwrap_or(0) as i32 as i64;
                    self.samples.push(Sample { offset, size, time: now.wrapping_add(shift) });
                    if self.samples.len() > 1 << 20 {
                        return None;
                    }
                    offset = offset.wrapping_add(size as u64);
                    now = now.wrapping_add(long);
                }
            }
            found = Some((found.map_or(begins, |(b, _)| b), now));
        }
        self.samples.reverse();
        found
    }

    fn next(&mut self, f: &mut File) -> Option<Sample> {
        while self.samples.is_empty() {
            let (at, time, _) = *self.all.get(self.next)?;
            self.next += 1;
            let (_, from, end) = top(f, at)?;
            self.read(f, from, end, time);
        }
        self.samples.pop()
    }

    /// Pieces begin with a picture that needs no other.
    fn seek(&mut self, time: i64) {
        self.next = self.all.partition_point(|p| p.2 <= time).saturating_sub(1);
        self.samples.clear();
    }
}

/// The box at a place in the file: its name, and where what is in it starts and ends.
fn top(f: &mut File, at: u64) -> Option<([u8; 4], u64, u64)> {
    let mut b = [0; 16];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut b[..8]).ok()?;
    let kind = b[4..8].try_into().unwrap();
    let (head, len) = match u32_at(&b, 0)? as u64 {
        0 => (8, f.metadata().ok()?.len().checked_sub(at)?),
        1 => {
            f.read_exact(&mut b[8..]).ok()?;
            (16, u64_at(&b, 8)?)
        }
        n => (8, n),
    };
    (len >= head).then_some((kind, at + head, at.checked_add(len)?))
}

enum Kind {
    Whole(Tables),
    Pieces(Pieces),
}

pub struct Mp4 {
    f: File,
    kind: Kind,
    /// How many units of time a second has, and which of them is the first to be seen.
    scale: f64,
    first: i64,
    info: Info,
}

impl Mp4 {
    pub fn new(mut f: File) -> Option<Mp4> {
        let mut at = 0;
        let mut moov = None;
        while let Some((kind, from, end)) = top(&mut f, at) {
            if &kind == b"moov" {
                moov = Some((from, end));
                break;
            }
            at = end;
        }
        let (from, end) = moov?;
        if end - from > TABLE || end > f.metadata().ok()?.len() {
            return None;
        }
        let mut moov = vec![0; (end - from) as usize];
        f.seek(SeekFrom::Start(from)).ok()?;
        f.read_exact(&mut moov).ok()?;
        for (_, trak) in boxes(&moov).filter(|(k, _)| k == b"trak") {
            if find(trak, &[b"mdia", b"hdlr"]).and_then(|b| b.get(8..12)) != Some(b"vide") {
                continue;
            }
            if let Some((track, first, scale, info, tables)) = track(&moov, trak) {
                let kind = if tables.count > 0 { Kind::Whole(tables) } else { Kind::Pieces(Pieces::new(&mut f, &moov, track)?) };
                let mut m = Mp4 { f, kind, scale, first, info };
                if let Kind::Pieces(p) = &m.kind
                    && m.info.length <= 0.0
                {
                    m.info.length = (p.end - first) as f64 / scale;
                }
                return Some(m);
            }
        }
        None
    }
}

fn track(moov: &[u8], trak: &[u8]) -> Option<(u32, i64, f64, Info, Tables)> {
    let head = find(trak, &[b"tkhd"])?;
    let wide = head.first()? == &1;
    let id = u32_at(head, if wide { 20 } else { 12 })?;
    let m = if wide { 52 } else { 40 };
    let turn = match (u32_at(head, m)? as i32, u32_at(head, m + 4)? as i32, u32_at(head, m + 12)? as i32, u32_at(head, m + 16)? as i32) {
        (0, 1.., ..=-1, 0) => 1,
        (..=-1, 0, 0, ..=-1) => 2,
        (0, ..=-1, 1.., 0) => 3,
        _ => 0,
    };
    let time = |b: &[u8]| -> Option<(u32, u64)> { Some(if b.first()? == &1 { (u32_at(b, 20)?, u64_at(b, 24)?) } else { (u32_at(b, 12)?, u32_at(b, 16)? as u64) }) };
    let (scale, long) = time(find(trak, &[b"mdia", b"mdhd"])?)?;
    let film = find(moov, &[b"mvhd"]).and_then(time).filter(|t| t.0 > 0);
    if scale == 0 {
        return None;
    }
    let stbl = find(trak, &[b"mdia", b"minf", b"stbl"])?;
    let (kind, about) = boxes(find(stbl, &[b"stsd"])?.get(8..)?).next()?;
    if &kind != b"avc1" && &kind != b"avc3" {
        return None;
    }
    let inside = about.get(78..)?;
    let config = find(inside, &[b"avcC"])?.to_vec();
    let aspect = find(inside, &[b"pasp"]).and_then(|b| Some((u32_at(b, 0)?, u32_at(b, 4)?))).filter(|a| a.0 > 0 && a.1 > 0);
    // What is cut off at the start, or waited for.
    let mut first = 0;
    if let Some(e) = find(trak, &[b"edts", b"elst"]) {
        let wide = e.first() == Some(&1);
        let mut wait = 0;
        for i in 0..u32_at(e, 4).unwrap_or(0).min(16) as usize {
            let at = 8 + i * if wide { 20 } else { 12 };
            let (long, from) = if wide { (u64_at(e, at)?, u64_at(e, at + 8)? as i64) } else { (u32_at(e, at)? as u64, u32_at(e, at + 4)? as i32 as i64) };
            if from >= 0 {
                first = from.wrapping_sub(wait);
                break;
            }
            wait = (long as f64 * scale as f64 / film.map_or(1.0, |f| f.0 as f64)) as i64;
        }
    }
    let mut length = if long == u32::MAX as u64 || long == u64::MAX { 0.0 } else { long as f64 / scale as f64 };
    if length == 0.0
        && let Some((scale, long)) = film
    {
        length = long as f64 / scale as f64;
    }
    Some((id, first, scale as f64, Info { config, length, turn, aspect }, Tables::new(stbl)))
}

impl Track for Mp4 {
    fn info(&self) -> &Info {
        &self.info
    }

    fn next(&mut self, out: &mut Vec<u8>) -> Option<f64> {
        let s = match &mut self.kind {
            Kind::Whole(t) => t.next()?,
            Kind::Pieces(p) => p.next(&mut self.f)?,
        };
        if s.size as usize > MOST {
            return None;
        }
        out.resize(s.size as usize, 0);
        self.f.seek(SeekFrom::Start(s.offset)).ok()?;
        self.f.read_exact(out).ok()?;
        Some(s.time.wrapping_sub(self.first) as f64 / self.scale)
    }

    fn seek(&mut self, to: f64) {
        let time = ((to * self.scale) as i64).saturating_add(self.first);
        match &mut self.kind {
            Kind::Whole(t) => t.seek(time),
            Kind::Pieces(p) => p.seek(time),
        }
    }
}
