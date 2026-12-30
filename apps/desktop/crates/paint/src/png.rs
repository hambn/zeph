//! PNG, both ways.

use crate::canvas::Color;
use crate::picture::{MOST_PIXELS, Picture};
use crate::shrink::{Ask, Shrink};
use crate::source::Source;
use sys::inflate::deflate;

pub fn decode(d: &[u8]) -> Option<Picture> {
    read(&mut Source::of(d), &Ask::ALL)
}

/// How the pixels are written, and what turns a line of them into colours.
struct Kind {
    depth: usize,
    kind: u8,
    channels: usize,
    /// One for each number a pixel can be, of those that name a colour.
    list: Vec<u32>,
    /// The colour that means see-through.
    key: Vec<usize>,
}

impl Kind {
    fn new(kind: u8, depth: usize, plte: &[u8], trns: &[u8]) -> Option<Kind> {
        let channels = match kind {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            6 => 4,
            _ => return None,
        };
        if !matches!(depth, 1 | 2 | 4 | 8 | 16) || (depth < 8 && channels > 1) || (kind == 3 && depth == 16) {
            return None;
        }
        let key: Vec<usize> = trns.as_chunks::<2>().0.iter().map(|c| (c[0] as usize) << 8 | c[1] as usize).collect();
        let list = match kind {
            3 => (0..1 << depth)
                .map(|p: usize| {
                    let c = plte.get(p * 3..p * 3 + 3).unwrap_or(&[0, 0, 0]);
                    Color(u32::from_be_bytes([trns.get(p).copied().unwrap_or(255), c[0], c[1], c[2]])).premul()
                })
                .collect(),
            0 if depth <= 8 => (0..1usize << depth)
                .map(|p| if key.first() == Some(&p) { 0 } else { 0xff00_0000 | (p * 255 / ((1 << depth) - 1)) as u32 * 0x10101 })
                .collect(),
            _ => Vec::new(),
        };
        Some(Kind { depth, kind, channels, list, key })
    }

    fn bits(&self) -> usize {
        self.channels * self.depth
    }

    /// `out[to + i * step]` is pixel `i` of the line, from `from` on.
    fn line(&self, row: &[u8], from: usize, out: &mut [u32], to: usize, step: usize) {
        let out = out.iter_mut().skip(to).step_by(step);
        let solid = |r: u8, g: u8, b: u8| 0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
        match (self.kind, self.depth) {
            (0 | 3, 8) => out.zip(&row[from..]).for_each(|(o, p)| *o = self.list[*p as usize]),
            (0 | 3, d) if d < 8 => {
                for (x, o) in (from..row.len() * 8 / d).zip(out) {
                    let bit = x * d;
                    *o = self.list[row[bit / 8] as usize >> (8 - d - bit % 8) & ((1 << d) - 1)];
                }
            }
            (2, 8) if self.key.len() != 3 => out.zip(row[from * 3..].as_chunks::<3>().0).for_each(|(o, c)| *o = solid(c[0], c[1], c[2])),
            (6, 8) => out.zip(row[from * 4..].as_chunks::<4>().0).for_each(|(o, c)| {
                *o = if c[3] == 255 { solid(c[0], c[1], c[2]) } else { Color(u32::from_be_bytes([c[3], c[0], c[1], c[2]])).premul() }
            }),
            _ => {
                let (n, wide) = (self.channels, self.depth / 8);
                for (p, o) in row[from * n * wide..].chunks_exact(n * wide).zip(out) {
                    // The high byte is enough for 16-bit samples.
                    let s = |c: usize| p[c * wide];
                    let hit = self.key.len() == n && (0..n).all(|c| self.key[c] == if wide == 2 { (s(c) as usize) << 8 | p[c * 2 + 1] as usize } else { s(c) as usize });
                    let a = if n % 2 == 0 { s(n - 1) } else if hit { 0 } else { 255 };
                    let c = if n < 3 { [a, s(0), s(0), s(0)] } else { [a, s(0), s(1), s(2)] };
                    *o = Color(u32::from_be_bytes(c)).premul();
                }
            }
        }
    }
}

/// Where the pixels of each round are, when a coarse picture comes first.
const ROUNDS: [(usize, usize, usize, usize); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

pub fn read(s: &mut Source, ask: &Ask) -> Option<Picture> {
    s.seek(16)?;
    let (w, h) = (s.be32()?, s.be32()?);
    let (depth, kind) = (s.byte()? as usize, s.byte()?);
    s.skip(2)?;
    let rounds = s.byte()? == 1;
    if !ask.sane(w, h) {
        return None;
    }
    let (mut plte, mut trns) = (Vec::new(), Vec::new());
    s.seek(8)?;
    let mut left = loop {
        let (len, tag) = (s.be32()?, s.take(4)?);
        match &tag[..] {
            b"IDAT" => break len,
            b"IEND" => return None,
            b"PLTE" if len <= 768 => plte = s.take(len)?,
            b"tRNS" if len <= 256 => trns = s.take(len)?,
            _ => s.skip(len)?,
        }
        s.skip(4)?;
    };
    let kind = Kind::new(kind, depth, &plte, &trns)?;
    let mut next = |b: &mut Vec<u8>| {
        while left == 0 {
            let mut head = || {
                s.skip(4)?;
                Some((s.be32()?, s.take(4)?))
            };
            match head() {
                Some((n, tag)) if tag == b"IDAT" => left = n,
                _ => return false,
            }
        }
        let there = s.ahead(1);
        let n = there.len().min(left);
        b.clear();
        b.extend_from_slice(&there[..n]);
        s.pass(n);
        left -= n;
        n > 0
    };
    if rounds {
        return in_rounds(w, h, &kind, ask, &mut next);
    }
    let mut out = Shrink::new(w, h, ask);
    let (x0, _, y0, y1) = ask.reach(w, h);
    let mut px = vec![0; w];
    lines(&[(w, h)], &kind, &mut next, &mut |_, y, row| {
        if y >= y0 {
            kind.line(row, x0, &mut px, x0, 1);
            out.row(y, &px);
        }
        y + 1 < y1 && !out.done()
    })
    .then(|| out.finish())
}

/// Only as many rounds as it takes for twice the size that is wanted: a
/// round leaves pixels out, which shows where there are fine lines.
fn in_rounds(w: usize, h: usize, kind: &Kind, ask: &Ask, next: &mut dyn FnMut(&mut Vec<u8>) -> bool) -> Option<Picture> {
    let (ow, oh) = ask.size(w, h);
    let p = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let less = ((p[2] - p[0]) * w as f32 / ow as f32).min((p[3] - p[1]) * h as f32 / oh as f32);
    let (step, count) = [(8, 1), (4, 3), (2, 5), (1, 7)].into_iter().find(|(s, _)| *s == 1 || *s as f32 * 2.0 <= less)?;
    let ask = &if step == 1 { *ask } else { Ask { w: ow, h: oh, part: Some(p) } };
    let (gw, gh) = (w.div_ceil(step), h.div_ceil(step));
    let (x0, x1, y0, y1) = ask.reach(gw, gh);
    let gw1 = x1 - x0;
    if gw1 * (y1 - y0) > MOST_PIXELS {
        return None;
    }
    let there: Vec<_> = ROUNDS[..count].iter().filter(|r| r.0 < w && r.1 < h).collect();
    let sizes: Vec<_> = there.iter().map(|r| ((w - r.0).div_ceil(r.2), (h - r.1).div_ceil(r.3))).collect();
    let mut grid = vec![0; gw1 * (y1 - y0)];
    let came = lines(&sizes, kind, next, &mut |k, y, row| {
        let (rx, ry, dx, dy) = *there[k];
        let y = (ry + y * dy) / step;
        if (y0..y1).contains(&y) {
            let (rx, dx) = (rx / step, dx / step);
            let from = x0.saturating_sub(rx).div_ceil(dx);
            if rx + from * dx < x1 {
                let at = (y - y0) * gw1;
                kind.line(row, from, &mut grid[at..at + gw1], rx + from * dx - x0, dx);
            }
        }
        true
    });
    let mut out = Shrink::new(gw, gh, ask);
    let mut px = vec![0; gw];
    for y in y0..y1 {
        px[x0..x1].copy_from_slice(&grid[(y - y0) * gw1..][..gw1]);
        out.row(y, &px);
    }
    came.then(|| out.finish())
}

/// Unpack line after line, for each round with its width and height, until
/// `to` has enough. Whether any came.
fn lines(rounds: &[(usize, usize)], kind: &Kind, next: &mut dyn FnMut(&mut Vec<u8>) -> bool, to: &mut dyn FnMut(usize, usize, &[u8]) -> bool) -> bool {
    let stride = |k: usize| (rounds[k].0 * kind.bits()).div_ceil(8) + 1;
    let step = kind.bits().div_ceil(8);
    let (mut row, mut up) = (Vec::with_capacity(stride(0)), Vec::new());
    let (mut k, mut y, mut any) = (0, 0, false);
    sys::inflate::flow(next, &mut |mut d| {
        while !d.is_empty() {
            if k == rounds.len() {
                return false;
            }
            let need = stride(k) - row.len();
            let n = need.min(d.len());
            row.extend_from_slice(&d[..n]);
            d = &d[n..];
            if n < need {
                break;
            }
            let (f, line) = row.split_at_mut(1);
            if !unfilter(f[0], line, if y == 0 { &[] } else { &up[1..] }, step) {
                return false;
            }
            any = true;
            if !to(k, y, line) {
                k = rounds.len();
                return false;
            }
            std::mem::swap(&mut row, &mut up);
            row.clear();
            y += 1;
            if y == rounds[k].1 {
                (k, y) = (k + 1, 0);
            }
        }
        true
    });
    any
}

/// `up` is the line before, and empty for the first.
fn unfilter(kind: u8, row: &mut [u8], up: &[u8], step: usize) -> bool {
    match (kind, up.is_empty()) {
        (0, _) | (2, true) => {}
        (1, _) | (4, true) => {
            for i in step..row.len() {
                row[i] = row[i].wrapping_add(row[i - step]);
            }
        }
        (2, _) => row.iter_mut().zip(up).for_each(|(r, u)| *r = r.wrapping_add(*u)),
        (3, _) => {
            for i in 0..row.len() {
                let l = if i >= step { row[i - step] as u32 } else { 0 };
                let u = up.get(i).copied().unwrap_or(0) as u32;
                row[i] = row[i].wrapping_add(((l + u) / 2) as u8);
            }
        }
        (4, _) => match step {
            3 => guess::<3>(row, up),
            4 => guess::<4>(row, up),
            _ => {
                let mut before = [0u8; 16];
                for (r, u) in row.chunks_mut(step).zip(up.chunks(step)) {
                    for i in 0..r.len() {
                        let a = before[i];
                        r[i] = r[i].wrapping_add(nearest(a, u[i], before[8 + i]));
                        (before[i], before[8 + i]) = (r[i], u[i]);
                    }
                }
            }
        },
        _ => return false,
    }
    true
}

fn guess<const N: usize>(row: &mut [u8], up: &[u8]) {
    let (mut a, mut c) = ([0u8; N], [0u8; N]);
    for (r, u) in row.as_chunks_mut::<N>().0.iter_mut().zip(up.as_chunks::<N>().0) {
        for i in 0..N {
            r[i] = r[i].wrapping_add(nearest(a[i], u[i], c[i]));
        }
        (a, c) = (*r, *u);
    }
}

/// Left, above or above on the left, whichever is nearest to what they
/// together make likely.
#[inline(always)]
fn nearest(a: u8, b: u8, c: u8) -> u8 {
    let (x, y, z) = (a as i16, b as i16, c as i16);
    let (pa, pb) = ((y - z).abs(), (x - z).abs());
    let pc = (x + y - 2 * z).abs();
    let near = if pb <= pc { b } else { c };
    if pa <= pb && pa <= pc { a } else { near }
}

pub fn encode(w: usize, h: usize, px: &[u32]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 4 + 1));
    for row in px.chunks_exact(w).take(h) {
        raw.push(1);
        let mut last = [0u8; 4];
        for &p in row {
            let a = p >> 24;
            let un = |v: u32| if a == 0 { 0 } else { ((v * 255 + a / 2) / a).min(255) as u8 };
            let c = [un(p >> 16 & 255), un(p >> 8 & 255), un(p & 255), a as u8];
            for i in 0..4 {
                raw.push(c[i].wrapping_sub(last[i]));
            }
            last = c;
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8], body: &[u8]| {
        out.extend((body.len() as u32).to_be_bytes());
        let s = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let crc = crc32(&out[s..]);
        out.extend(crc.to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &deflate(&raw));
    chunk(b"IEND", &[]);
    out
}

fn crc32(d: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 }));
    !d.iter().fold(!0u32, |c, b| table[((c ^ *b as u32) & 255) as usize] ^ c >> 8)
}
