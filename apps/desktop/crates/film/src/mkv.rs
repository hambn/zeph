//! Matroska and WebM: elements in elements, with the film in small groups.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use crate::{Info, MOST, Track};

const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const TIME: u32 = 0xE7;
const GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const SIMPLE: u32 = 0xA3;

pub struct Mkv {
    f: BufReader<File>,
    at: u64,
    end: u64,
    track: u64,
    /// How many seconds a unit of time is.
    unit: f64,
    /// When the group being read begins.
    group: u64,
    /// Where groups begin, by when.
    cues: Vec<(u64, u64)>,
    first: u64,
    /// What every picture starts with, and the file leaves out.
    lead: Vec<u8>,
    info: Info,
}

/// A number with its length in the zeros it starts with. `whole` keeps the bit that ends them.
fn number(b: &[u8], whole: bool) -> Option<(u64, usize)> {
    let first = *b.first()?;
    let n = first.leading_zeros() as usize + 1;
    if n > 8 {
        return None;
    }
    let start = if whole { first as u64 } else { first as u64 & ((1 << (8 - n)) - 1) };
    Some((b.get(1..n)?.iter().fold(start, |v, &b| v << 8 | b as u64), n))
}

/// Elements of something small, by number.
fn elements(b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (id, n) = number(b.get(at..)?, true)?;
        let (len, m) = number(b.get(at + n..)?, false)?;
        let from = at + n + m;
        at = from.saturating_add(usize::try_from(len).ok()?).min(b.len());
        Some((id as u32, b.get(from..at)?))
    })
}

fn find(b: &[u8], id: u32) -> Option<&[u8]> {
    elements(b).find(|e| e.0 == id).map(|e| e.1)
}

fn uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |v, &b| v << 8 | b as u64)
}

fn float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f32::from_be_bytes(b.try_into().unwrap()) as f64,
        8 => f64::from_be_bytes(b.try_into().unwrap()),
        _ => 0.0,
    }
}

impl Mkv {
    pub fn new(f: File) -> Option<Mkv> {
        let end = f.metadata().ok()?.len();
        let info = Info { config: Vec::new(), length: 0.0, turn: 0, aspect: None };
        let f = BufReader::with_capacity(1 << 16, f);
        let mut m = Mkv { f, at: 0, end, track: 0, unit: 0.001, group: 0, cues: Vec::new(), first: 0, lead: Vec::new(), info };
        if m.element()?.0 != 0x1A45_DFA3 {
            return None;
        }
        let (mut start, mut cues, mut long) = (0, None, 0.0);
        m.at = 0;
        loop {
            let (id, from, len) = m.element()?;
            let inside = |m: &mut Mkv| m.bytes(from, len);
            match id {
                SEGMENT => {
                    start = from;
                    m.at = from;
                    continue;
                }
                CLUSTER => {
                    m.first = m.at;
                    break;
                }
                0x1549_A966 => {
                    let b = inside(&mut m)?;
                    m.unit = find(&b, 0x2A_D7B1).map_or(1e6, |b| uint(b) as f64) / 1e9;
                    long = find(&b, 0x4489).map_or(0.0, float);
                }
                0x1654_AE6B => {
                    let b = inside(&mut m)?;
                    elements(&b).filter(|e| e.0 == 0xAE).any(|e| m.picture(e.1).is_some());
                }
                // Where other things are: only the places to go to matter.
                0x114D_9B74 => {
                    let b = inside(&mut m)?;
                    for (_, s) in elements(&b).filter(|e| e.0 == 0x4DBB) {
                        if find(s, 0x53AB).map(uint) == Some(0x1C53_BB6B) {
                            cues = find(s, 0x53AC).map(|b| start + uint(b));
                        }
                    }
                }
                0x1C53_BB6B => m.places(from, len, start),
                _ => {}
            }
            m.at = from.checked_add(len?)?;
        }
        if m.track == 0 {
            return None;
        }
        if let Some(at) = cues.filter(|_| m.cues.is_empty()) {
            m.at = at;
            if let Some((0x1C53_BB6B, from, len)) = m.element() {
                m.places(from, len, start);
            }
        }
        m.cues.retain(|c| c.1 >= m.first);
        m.cues.sort_unstable();
        m.info.length = (long * m.unit).max(0.0);
        m.at = m.first;
        Some(m)
    }

    /// The number, start and length of the element at `at`. No length when it isn't known.
    fn element(&mut self) -> Option<(u32, u64, Option<u64>)> {
        let mut b = [0; 12];
        let n = self.end.checked_sub(self.at)?.min(12) as usize;
        self.go(self.at)?;
        self.f.read_exact(&mut b[..n]).ok()?;
        let (id, n) = number(&b, true).filter(|n| n.1 <= 4)?;
        let (len, m) = number(&b[n..], false)?;
        let unknown = len == (1 << (7 * m)) - 1;
        Some((id as u32, self.at + (n + m) as u64, (!unknown).then_some(len)))
    }

    /// Without giving up what is read ahead.
    fn go(&mut self, at: u64) -> Option<()> {
        let now = self.f.stream_position().ok()?;
        self.f.seek_relative(at.wrapping_sub(now) as i64).ok()
    }

    fn bytes(&mut self, from: u64, len: Option<u64>) -> Option<Vec<u8>> {
        let len = len.filter(|&n| n <= MOST as u64 && from + n <= self.end)?;
        let mut b = vec![0; len as usize];
        self.f.seek(SeekFrom::Start(from)).ok()?;
        self.f.read_exact(&mut b).ok()?;
        Some(b)
    }

    /// A track, if it is one of pictures that we can read.
    fn picture(&mut self, b: &[u8]) -> Option<()> {
        if uint(find(b, 0x83)?) != 1 || find(b, 0x86)? != b"V_MPEG4/ISO/AVC" {
            return None;
        }
        let mut lead = Vec::new();
        if let Some(c) = find(b, 0x6D80) {
            let one = find(find(c, 0x6240)?, 0x5034)?;
            // Only what is the same at every start may be left out.
            if find(one, 0x4254).map_or(0, uint) != 3 {
                return None;
            }
            lead = find(one, 0x4255)?.to_vec();
        }
        self.info.config = find(b, 0x63A2)?.to_vec();
        self.track = uint(find(b, 0xD7)?);
        self.lead = lead;
        let v = find(b, 0xE0)?;
        let size = [0xB0, 0xBA, 0x54B0, 0x54BA].map(|id| find(v, id).map_or(0, uint));
        if find(v, 0x54B2).map_or(0, uint) == 0 && size.iter().all(|s| (1..=1 << 14).contains(s)) {
            let a = ((size[2] * size[1]) as u32, (size[3] * size[0]) as u32);
            self.info.aspect = (a.0 != a.1).then_some(a);
        }
        if let Some(p) = find(v, 0x7670).and_then(|p| find(p, 0x7675)) {
            // Turned to the left, in degrees.
            self.info.turn = (-float(p) / 90.0).round().rem_euclid(4.0) as u32;
        }
        Some(())
    }

    fn places(&mut self, from: u64, len: Option<u64>, start: u64) {
        let Some(b) = self.bytes(from, len) else { return };
        for (_, c) in elements(&b).filter(|e| e.0 == 0xBB) {
            let time = find(c, 0xB3).map_or(0, uint);
            let ours = elements(c).filter(|e| e.0 == 0xB7).find(|e| find(e.1, 0xF7).map(uint) == Some(self.track));
            if let Some(at) = ours.and_then(|e| find(e.1, 0xF1)) {
                self.cues.push((time, start.saturating_add(uint(at))));
            }
        }
    }

    /// Goes on to the next group, for files that don't say where they are.
    fn next_group(&mut self) -> Option<u64> {
        loop {
            let at = self.at;
            let (id, from, len) = self.element()?;
            if id == CLUSTER {
                self.at = from;
                let (id, from, len) = self.element()?;
                if id == TIME {
                    self.group = uint(&self.bytes(from, len)?);
                }
                self.at = from;
                return Some(at);
            }
            self.at = from.checked_add(len?)?;
        }
    }
}

impl Track for Mkv {
    fn info(&self) -> &Info {
        &self.info
    }

    fn next(&mut self, out: &mut Vec<u8>) -> Option<f64> {
        loop {
            let (id, from, len) = self.element()?;
            match id {
                SEGMENT | CLUSTER | GROUP => {
                    self.at = from;
                    continue;
                }
                TIME => self.group = uint(&self.bytes(from, len)?),
                BLOCK | SIMPLE => {
                    let len = len.filter(|&n| n <= MOST as u64)?;
                    let mut b = [0; 12];
                    let n = len.min(12) as usize;
                    self.go(from)?;
                    self.f.read_exact(&mut b[..n]).ok()?;
                    let (track, n) = number(&b[..n], false)?;
                    // Several in one are only made for sound.
                    if track == self.track && len >= n as u64 + 3 && b[n + 2] & 6 == 0 {
                        let shift = i16::from_be_bytes([b[n], b[n + 1]]);
                        out.clear();
                        out.extend(&self.lead);
                        let lead = out.len();
                        out.resize(lead + len as usize - n - 3, 0);
                        self.go(from + n as u64 + 3)?;
                        self.f.read_exact(&mut out[lead..]).ok()?;
                        self.at = from + len;
                        return Some(self.group.wrapping_add_signed(shift as i64) as f64 * self.unit);
                    }
                }
                _ => {}
            }
            self.at = from.checked_add(len?)?;
        }
    }

    fn seek(&mut self, to: f64) {
        let time = (to / self.unit).max(0.0) as u64;
        self.at = self.first;
        if !self.cues.is_empty() {
            let i = self.cues.partition_point(|c| c.0 <= time);
            self.at = self.cues[i.saturating_sub(1)].1;
            return;
        }
        let mut best = self.first;
        while let Some(at) = self.next_group() {
            if self.group > time {
                break;
            }
            best = at;
        }
        self.at = best;
    }
}
