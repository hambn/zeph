//! JPEG, baseline and progressive. Read a line of blocks at a time, and in an
//! eighth, a quarter or half of its size when that is enough.

use crate::picture::{Picture, turned};
use crate::shrink::{Ask, Shrink};
use crate::source::Source;

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35,
    42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// How many bits are looked up at once.
const FAST: u32 = 9;
/// A number that isn't needed at the size that is made.
const LEFT_OUT: u8 = 255;

#[derive(Clone)]
struct Codes {
    /// By the next bits: symbol and length, or no length for a longer one.
    fast: [(u8, u8); 1 << FAST],
    /// For each length, where its codes end, and what leads to the symbol.
    end: [u32; 17],
    shift: [i32; 17],
    symbols: Vec<u8>,
}

impl Codes {
    fn new(counts: &[u8], symbols: &[u8]) -> Option<Codes> {
        let mut c = Codes { fast: [(0, 0); 1 << FAST], end: [0; 17], shift: [0; 17], symbols: symbols.to_vec() };
        let (mut code, mut k) = (0u32, 0);
        for l in 1..=16u32 {
            c.shift[l as usize] = k as i32 - code as i32;
            for _ in 0..counts[l as usize - 1] {
                if code >= 1 << l {
                    return None;
                }
                if l <= FAST {
                    let at = (code as usize) << (FAST - l);
                    c.fast[at..at + (1 << (FAST - l))].fill((symbols[k], l as u8));
                }
                (code, k) = (code + 1, k + 1);
            }
            c.end[l as usize] = code << (16 - l);
            code <<= 1;
        }
        Some(c)
    }
}

#[derive(Default)]
struct Part {
    id: u8,
    h: usize,
    v: usize,
    q: usize,
    dc: usize,
    ac: usize,
    pred: i32,
    /// Blocks in a line, over whole units.
    bw: usize,
    /// How large a block is made.
    nx: usize,
    ny: usize,
    /// Where a number goes in its block, by its place in the file.
    slot: Vec<u8>,
    /// One line of units as it is made.
    plane: Vec<u8>,
    /// For pictures that come in several rounds: which numbers of each block
    /// aren't zero, and those of the blocks that are needed.
    flags: Vec<u64>,
    coef: Vec<i16>,
}

struct Bits<'a, 'b> {
    s: &'a mut Source<'b>,
    hold: u64,
    n: u32,
    /// How many of them were made up, as there were none left.
    made: u32,
}

impl Bits<'_, '_> {
    #[inline]
    fn fill(&mut self) {
        let d = self.s.ahead(16);
        let mut i = 0;
        while self.n <= 56 {
            let mut b = d.get(i).copied().unwrap_or(0xff);
            if b == 0xff {
                if d.get(i + 1) == Some(&0) {
                    i += 2;
                } else {
                    // A marker, or the end.
                    b = 0;
                    self.made += 8;
                }
            } else {
                i += 1;
            }
            self.hold |= (b as u64) << (56 - self.n);
            self.n += 8;
        }
        self.s.pass(i);
    }

    /// Whether more was read than there was.
    fn over(&self) -> bool {
        self.made > self.n
    }

    #[inline]
    fn take(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if self.n < n {
            self.fill();
        }
        let v = self.hold >> (64 - n);
        self.hold <<= n;
        self.n -= n;
        v as i32
    }

    #[inline]
    fn symbol(&mut self, c: &Codes) -> Option<u8> {
        if self.n < 16 {
            self.fill();
        }
        let (mut s, l) = c.fast[(self.hold >> (64 - FAST)) as usize];
        let mut l = l as u32;
        if l == 0 {
            let next = (self.hold >> 48) as u32;
            l = (FAST + 1..=16).find(|l| next < c.end[*l as usize])?;
            s = *c.symbols.get(((next >> (16 - l)) as i32 + c.shift[l as usize]) as usize)?;
        }
        self.hold <<= l;
        self.n -= l;
        Some(s)
    }

    #[inline]
    fn signed(&mut self, n: u32) -> i32 {
        let v = self.take(n);
        if n > 0 && v < 1 << (n - 1) { v - (1 << n) + 1 } else { v }
    }
}

fn word(d: &[u8], i: usize) -> Option<usize> {
    Some((*d.get(i)? as usize) << 8 | *d.get(i + 1)? as usize)
}

/// Go to the next marker, over what is no part of any, and say which it is.
fn marker(s: &mut Source) -> Option<u8> {
    loop {
        let d = s.ahead(2);
        if d.len() < 2 {
            return None;
        }
        // The last byte may be the first of a marker.
        let i = d[..d.len() - 1].iter().position(|b| *b == 0xff).unwrap_or(d.len() - 1);
        let m = d.get(i + 1).copied();
        s.pass(i);
        match m {
            None => {}
            Some(0xff) => s.pass(1),
            Some(0 | 0xd0..=0xd8) => s.pass(2),
            Some(m) => {
                s.pass(2);
                return Some(m);
            }
        }
    }
}

/// Width and height as it is to be seen.
pub fn measure(s: &mut Source) -> Option<(usize, usize)> {
    let mut turn = 1;
    loop {
        let m = marker(s)?;
        let len = s.be16()?.checked_sub(2)?;
        match m {
            0xc0..=0xc2 => {
                let b = s.take(5)?;
                let (w, h) = (word(&b, 3)?, word(&b, 1)?);
                return Some(if turn >= 5 { (h, w) } else { (w, h) });
            }
            0xe1 => turn = turn.max(orientation(&s.take(len)?)),
            _ => s.skip(len)?,
        }
    }
}

/// The camera's rotation, from the EXIF block.
fn orientation(d: &[u8]) -> u32 {
    let find = || -> Option<u32> {
        let t = d.strip_prefix(b"Exif\0\0")?;
        let le = t.starts_with(b"II");
        let n2 = |i: usize| t.get(i..i + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) } as usize);
        let at = if le { n2(4)? | n2(6)? << 16 } else { n2(4)? << 16 | n2(6)? };
        (0..n2(at)?).map(|k| at + 2 + k * 12).find(|r| n2(*r) == Some(0x112)).and_then(|r| n2(r + 8)).map(|v| v as u32)
    };
    find().filter(|t| (1..=8).contains(t)).unwrap_or(1)
}

/// What is known of the whole picture.
#[derive(Default)]
struct Frame {
    w: usize,
    h: usize,
    hmax: usize,
    vmax: usize,
    /// Units in a line, and lines of them.
    uw: usize,
    uh: usize,
    /// Those that are needed.
    ux: (usize, usize),
    uy: (usize, usize),
    /// How many pixels a block of the finest part is made to.
    n: usize,
    /// The columns and rows that are needed, at that size.
    x: (usize, usize),
    y: (usize, usize),
    progressive: bool,
    adobe: Option<u8>,
}

impl Frame {
    /// How large the picture is as it is made.
    fn made(&self) -> (usize, usize) {
        ((self.w * self.n).div_ceil(8), (self.h * self.n).div_ceil(8))
    }

    /// Choose the size it is made at, and see what is needed for that.
    fn plan(&mut self, ask: &Ask, parts: &mut [Part]) -> Ask {
        let (w, h) = (self.w as f32, self.h as f32);
        let (ow, oh) = ask.size(self.w, self.h);
        let p = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let less = ((p[2] - p[0]) * w / ow as f32).min((p[3] - p[1]) * h / oh as f32);
        self.n = [1, 2, 4].into_iter().find(|n| 8.0 / *n as f32 <= less).unwrap_or(8);
        let (mw, mh) = self.made();
        let ask = if self.n == 8 {
            *ask
        } else {
            // The last pixel may be more than the picture has.
            let (fx, fy) = (w * self.n as f32 / 8.0 / mw as f32, h * self.n as f32 / 8.0 / mh as f32);
            Ask { w: ow, h: oh, part: Some([p[0] * fx, p[1] * fy, p[2] * fx, p[3] * fy]) }
        };
        let (x0, x1, y0, y1) = ask.reach(mw, mh);
        (self.x, self.y) = ((x0, x1), (y0, y1));
        let (sx, sy) = (self.n * self.hmax, self.n * self.vmax);
        (self.ux, self.uy) = ((x0 / sx, x1.div_ceil(sx)), (y0 / sy, y1.div_ceil(sy)));
        for p in parts {
            // The coarser parts are made larger, for as long as they can be.
            let size = |most: usize, own: usize| (self.n * most).div_ceil(own).next_power_of_two().min(8);
            (p.nx, p.ny) = (size(self.hmax, p.h), size(self.vmax, p.v));
            p.bw = self.uw * p.h;
            p.slot = ZIGZAG.iter().map(|z| ((z % 8) as usize, (z / 8) as usize)).map(|(x, y)| if x < p.nx && y < p.ny { (y * p.nx + x) as u8 } else { LEFT_OUT }).collect();
            p.plane = vec![128; p.bw * p.nx * p.v * p.ny];
        }
        ask
    }
}

/// What a picture that comes in several rounds may take, and how many blocks
/// are gone through in all of them.
const MOST: usize = 128 << 20;
const BLOCKS: usize = 1 << 27;

/// Makes pixels of the parts of a picture as they are in the file.
pub type Parts<'a> = &'a mut dyn FnMut(&[[u8; 4]], &mut [u32]);

pub fn read(s: &mut Source, ask: &Ask) -> Option<Picture> {
    open(s, ask, None)
}

/// The same for a picture in a document, which knows best what its colours are
/// and which way up it is. `parts` gets one, three or four of them for a pixel.
pub fn parts(s: &mut Source, ask: &Ask, parts: Parts) -> Option<Picture> {
    open(s, ask, Some(parts))
}

fn open(s: &mut Source, ask: &Ask, mut own: Option<Parts>) -> Option<Picture> {
    let mut quant = [[1i32; 64]; 4];
    let mut codes: [Option<Codes>; 8] = Default::default();
    let mut parts: Vec<Part> = Vec::new();
    let mut f = Frame::default();
    let (mut restart, mut turn) = (0, 1);
    let mut out: Option<Shrink> = None;
    let mut rounds = false;
    let mut left = BLOCKS;
    s.seek(2)?;
    while let Some(m) = marker(s) {
        if m == 0xd9 {
            break;
        }
        let Some(b) = s.be16().and_then(|n| s.take(n.checked_sub(2)?)) else { break };
        match m {
            0xe1 if own.is_none() && b.starts_with(b"Exif") => turn = orientation(&b),
            0xee if b.starts_with(b"Adobe") => f.adobe = b.get(11).copied(),
            0xdb => {
                let mut k = 0;
                while k < b.len() {
                    let (wide, id) = (b[k] >> 4 != 0, (b[k] & 3) as usize);
                    k += 1;
                    for z in ZIGZAG {
                        quant[id][z as usize] = if wide { word(&b, k)? as i32 } else { *b.get(k)? as i32 };
                        k += if wide { 2 } else { 1 };
                    }
                }
            }
            0xc4 => {
                let mut k = 0;
                while k + 17 <= b.len() {
                    let id = ((b[k] >> 4 & 1) * 4 + (b[k] & 3)) as usize;
                    let counts = &b[k + 1..k + 17];
                    let n = counts.iter().map(|n| *n as usize).sum::<usize>();
                    codes[id] = Some(Codes::new(counts, b.get(k + 17..k + 17 + n)?)?);
                    k += 17 + n;
                }
            }
            0xc0..=0xc2 => {
                f.progressive = m == 0xc2;
                (f.h, f.w) = (word(&b, 1)?, word(&b, 3)?);
                if b[0] != 8 || !parts.is_empty() || !ask.before(turn).sane(f.w, f.h) {
                    return None;
                }
                for c in b.get(6..)?.as_chunks::<3>().0 {
                    let (ch, cv) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if ch == 0 || cv == 0 || ch > 4 || cv > 4 {
                        return None;
                    }
                    parts.push(Part { id: c[0], h: ch, v: cv, q: (c[2] & 3) as usize, ..Default::default() });
                }
                if !matches!(parts.len(), 1 | 3 | 4) {
                    return None;
                }
                if let [one] = &mut parts[..] {
                    (one.h, one.v) = (1, 1);
                }
                f.hmax = parts.iter().map(|p| p.h).max()?;
                f.vmax = parts.iter().map(|p| p.v).max()?;
                (f.uw, f.uh) = (f.w.div_ceil(8 * f.hmax), f.h.div_ceil(8 * f.vmax));
                let ask = f.plan(&ask.before(turn), &mut parts);
                let (mw, mh) = f.made();
                out = Some(Shrink::new(mw, mh, &ask));
            }
            0xc3 | 0xc5..=0xcf => return None,
            0xdd => restart = word(&b, 0)?,
            0xda => {
                let out = out.as_mut()?;
                let n = *b.first()? as usize;
                let mut scan = Vec::new();
                for c in b.get(1..1 + n * 2)?.as_chunks::<2>().0 {
                    let k = parts.iter().position(|p| p.id == c[0])?;
                    parts[k].dc = (c[1] >> 4 & 3) as usize;
                    parts[k].ac = 4 + (c[1] & 3) as usize;
                    scan.push(k);
                }
                if scan.is_empty() {
                    return None;
                }
                let t = b.get(1 + n * 2..4 + n * 2)?;
                let spec = Scan { from: t[0] as usize, to: (t[1] as usize).min(63), high: (t[2] >> 4) as u32, low: (t[2] & 15).min(13) as u32, progressive: f.progressive };
                if !f.progressive && scan.len() == parts.len() {
                    // All of it comes in one go, and is made on the way.
                    scan_data(s, &f, &mut parts, &scan, &codes, &spec, restart, &mut |parts, uy| {
                        lay(&f, parts, uy, out, &mut own);
                        !out.done()
                    }, &quant);
                    break;
                }
                // Each block is gone through once more.
                let blocks: usize = scan.iter().map(|k| parts[*k].bw * f.uh * parts[*k].v).sum();
                match left.checked_sub(blocks) {
                    Some(l) => left = l,
                    None => break,
                }
                if !rounds {
                    rounds = true;
                    let all = |p: &Part| p.bw * f.uh * p.v * 8 + (f.ux.1 - f.ux.0) * p.h * (f.uy.1 - f.uy.0) * p.v * p.nx * p.ny * 2;
                    if parts.iter().map(all).sum::<usize>() > MOST {
                        return None;
                    }
                    for p in &mut parts {
                        p.flags = vec![0; p.bw * f.uh * p.v];
                        p.coef = vec![0; (f.ux.1 - f.ux.0) * p.h * (f.uy.1 - f.uy.0) * p.v * p.nx * p.ny];
                    }
                }
                scan_data(s, &f, &mut parts, &scan, &codes, &spec, restart, &mut |_, _| true, &quant);
            }
            _ => {}
        }
    }
    let mut out = out?;
    if rounds {
        for uy in f.uy.0..f.uy.1 {
            for p in &mut parts {
                let (size, made) = (p.nx * p.ny, Made::new(p, &quant[p.q]));
                let wide = (f.ux.1 - f.ux.0) * p.h;
                for v in 0..p.v {
                    for x in 0..wide {
                        let bx = f.ux.0 * p.h + x;
                        let flags = p.flags[(uy * p.v + v) * p.bw + bx];
                        let at = (((uy - f.uy.0) * p.v + v) * wide + x) * size;
                        made.block(&p.coef[at..at + size], flags, &mut p.plane[v * p.ny * p.bw * p.nx + bx * p.nx..], p.bw * p.nx);
                    }
                }
            }
            lay(&f, &mut parts, uy, &mut out, &mut own);
        }
    }
    Some(turned(out.finish(), turn))
}

/// One line of units becomes lines of pixels.
fn lay(f: &Frame, parts: &mut [Part], uy: usize, out: &mut Shrink, own: &mut Option<Parts>) {
    let high = f.n * f.vmax;
    let (x0, x1) = f.x;
    let mut px = vec![0u32; f.made().0];
    let mut raw = vec![[0u8; 4]; if own.is_some() { x1 - x0 } else { 0 }];
    let named = parts.iter().map(|p| p.id).eq(*b"RGB");
    let mut wide: Vec<Vec<u8>> = parts.iter().map(|_| vec![0; x1 - x0]).collect();
    let mut last = vec![usize::MAX; parts.len()];
    for y in (uy * high).max(f.y.0)..((uy + 1) * high).min(f.y.1) {
        for (k, p) in parts.iter().enumerate() {
            let row = (y - uy * high) * p.v * p.ny / high;
            if std::mem::replace(&mut last[k], row) == row {
                continue;
            }
            let from = &p.plane[row * p.bw * p.nx..][..p.bw * p.nx];
            let (a, b) = (p.h * p.nx, f.n * f.hmax);
            if a == b {
                wide[k].copy_from_slice(&from[x0..x1]);
            } else if a * 2 == b {
                // Softly from one to the next, or the edges of colours have steps.
                for (o, x) in wide[k].iter_mut().zip(x0..) {
                    let i = x / 2;
                    let near = if x % 2 == 0 { i.saturating_sub(1) } else { (i + 1).min(from.len() - 1) };
                    *o = ((from[i] as u32 * 3 + from[near] as u32 + 2) / 4) as u8;
                }
            } else {
                wide[k].iter_mut().zip(x0..).for_each(|(o, x)| *o = from[x * a / b]);
            }
        }
        let clamp = |v: i32| v.clamp(0, 255) as u32;
        let rgb = |yy: u8, cb: u8, cr: u8| {
            let (yy, cb, cr) = (yy as i32, cb as i32 - 128, cr as i32 - 128);
            (clamp(yy + ((91881 * cr + 32768) >> 16)), clamp(yy - ((22554 * cb + 46802 * cr + 32768) >> 16)), clamp(yy + ((116130 * cb + 32768) >> 16)))
        };
        let to = &mut px[x0..x1];
        let plain = if wide.len() == 4 { f.adobe != Some(2) } else { f.adobe == Some(0) || (f.adobe.is_none() && named) };
        if let Some(own) = own {
            for (k, w) in wide.iter().enumerate() {
                raw.iter_mut().zip(w).for_each(|(o, v)| o[k] = *v);
            }
            if wide.len() > 2 && !plain {
                for o in &mut raw {
                    let (r, g, b) = rgb(o[0], o[1], o[2]);
                    let turn = if wide.len() == 4 { 255 } else { 0 };
                    (o[0], o[1], o[2]) = (r as u8 ^ turn, g as u8 ^ turn, b as u8 ^ turn);
                }
            }
            own(&raw, to);
            out.row(y, &px);
            continue;
        }
        let solid = |(r, g, b): (u32, u32, u32)| 0xff00_0000 | r << 16 | g << 8 | b;
        match &wide[..] {
            [a] => to.iter_mut().zip(a).for_each(|(o, v)| *o = 0xff00_0000 | *v as u32 * 0x10101),
            [a, b, c, rest @ ..] => {
                for (((o, a), b), c) in to.iter_mut().zip(a).zip(b).zip(c) {
                    *o = solid(if plain { (*a as u32, *b as u32, *c as u32) } else { rgb(*a, *b, *c) });
                }
                if let [k] = rest {
                    for (o, k) in to.iter_mut().zip(k) {
                        // The colours of ink that were turned into light are the other way round.
                        let turn = if plain { 0 } else { 255 };
                        let c = |by: u32| (*o >> by & 255 ^ turn) * *k as u32 / 255;
                        *o = solid((c(16), c(8), c(0)));
                    }
                }
            }
            _ => {}
        }
        out.row(y, &px);
    }
}

struct Scan {
    from: usize,
    to: usize,
    high: u32,
    low: u32,
    progressive: bool,
}

/// `line` is told of every line of units that is made, and says whether more
/// is needed.
#[allow(clippy::too_many_arguments)]
fn scan_data(
    src: &mut Source,
    f: &Frame,
    parts: &mut [Part],
    scan: &[usize],
    codes: &[Option<Codes>; 8],
    s: &Scan,
    restart: usize,
    line: &mut dyn FnMut(&mut [Part], usize) -> bool,
    quant: &[[i32; 64]; 4],
) {
    let mut b = Bits { s: src, hold: 0, n: 0, made: 0 };
    let mut run = 0u32;
    for k in scan {
        parts[*k].pred = 0;
    }
    let whole = parts[scan[0]].flags.is_empty();
    let made: Vec<Option<Made>> = parts.iter().map(|p| whole.then(|| Made::new(p, &quant[p.q]))).collect();
    // A scan of one component covers only the blocks that hold picture.
    let single = scan.len() == 1;
    let (uw, uh, last) = if single {
        let p = &parts[scan[0]];
        ((f.w * p.h).div_ceil(8 * f.hmax), (f.h * p.v).div_ceil(8 * f.vmax), f.uy.1 * p.v)
    } else {
        (f.uw, f.uh, f.uy.1)
    };
    let mut left = restart;
    // Broken, until it starts anew.
    let mut lost = false;
    let mut spare = [0i16; 64];
    for uy in 0..uh.min(last) {
        for ux in 0..uw {
            if restart > 0 {
                if left == 0 {
                    // What is left of the last bits goes with them.
                    (b.hold, b.n, b.made) = (0, 0, 0);
                    loop {
                        let d = b.s.ahead(2);
                        match d {
                            [0xff, 0xd0..=0xd7, ..] => break b.s.pass(2),
                            [0xff, 0 | 0xff, ..] => b.s.pass(1),
                            // Another marker: this is all there is.
                            [0xff, ..] | [_] | [] => return end(line, parts, uy, f, whole),
                            _ => {
                                let n = d.iter().position(|b| *b == 0xff).unwrap_or(d.len());
                                b.s.pass(n);
                            }
                        }
                    }
                    (run, lost, left) = (0, false, restart);
                    for k in scan {
                        parts[*k].pred = 0;
                    }
                }
                left -= 1;
            }
            for &k in scan {
                let p = &mut parts[k];
                let (bh, bv) = if single { (1, 1) } else { (p.h, p.v) };
                for v in 0..bv {
                    for x in 0..bh {
                        let (bx, by) = (ux * bh + x, uy * bv + v);
                        let needed = (f.ux.0 * p.h..f.ux.1 * p.h).contains(&bx) && (f.uy.0 * p.v..f.uy.1 * p.v).contains(&by);
                        let size = p.nx * p.ny;
                        let mut none = 0;
                        let (block, flags) = if whole {
                            (&mut spare[..], &mut none)
                        } else {
                            let at = ((by.wrapping_sub(f.uy.0 * p.v)).wrapping_mul((f.ux.1 - f.ux.0) * p.h)).wrapping_add(bx.wrapping_sub(f.ux.0 * p.h)).wrapping_mul(size);
                            (if needed { &mut p.coef[at..at + size] } else { &mut spare[..] }, &mut p.flags[by * p.bw + bx])
                        };
                        if !lost {
                            let (dc, ac) = (codes[p.dc].as_ref(), codes[p.ac].as_ref());
                            lost = read_block(&mut b, block, flags, &p.slot, &mut p.pred, dc, ac, s, &mut run).is_none() || b.over();
                        }
                        if whole && needed {
                            let at = (by - uy * bv) * p.ny * p.bw * p.nx + bx * p.nx;
                            if let Some(m) = &made[k] {
                                if lost {
                                    *flags = 0;
                                    spare[0] = 0;
                                }
                                m.block(&spare, *flags, &mut p.plane[at..], p.bw * p.nx);
                            }
                        }
                        if whole {
                            spare[..if *flags > 1 { 64 } else { 1 }].fill(0);
                        }
                    }
                }
            }
            if lost && restart == 0 {
                return end(line, parts, uy, f, whole);
            }
        }
        if whole && uy >= f.uy.0 && !line(parts, uy) {
            return;
        }
    }
}

/// Nothing more comes: what is there of this line is still shown.
fn end(line: &mut dyn FnMut(&mut [Part], usize) -> bool, parts: &mut [Part], uy: usize, f: &Frame, whole: bool) {
    if whole && uy >= f.uy.0 {
        line(parts, uy);
    }
}

#[allow(clippy::too_many_arguments)]
fn read_block(
    b: &mut Bits,
    block: &mut [i16],
    flags: &mut u64,
    slot: &[u8],
    pred: &mut i32,
    dc: Option<&Codes>,
    ac: Option<&Codes>,
    s: &Scan,
    run: &mut u32,
) -> Option<()> {
    let slot: &[u8; 64] = slot.try_into().ok()?;
    if s.from == 0 && s.high > 0 {
        if b.take(1) == 1 {
            block[0] |= 1 << s.low;
            *flags |= 1;
        }
        return Some(());
    }
    let mut set = |k: usize, v: i16, flags: &mut u64| {
        if v != 0 {
            *flags |= 1 << k;
        }
        if let Some(c) = block.get_mut(slot[k] as usize) {
            *c = v;
        }
    };
    if s.from == 0 {
        let n = b.symbol(dc?)? as u32;
        *pred += b.signed(n.min(16));
        set(0, (*pred << s.low) as i16, flags);
        if s.progressive {
            return Some(());
        }
        let ac = ac?;
        let mut k = 1;
        while k < 64 {
            let rs = b.symbol(ac)?;
            let (r, n) = ((rs >> 4) as usize, (rs & 15) as u32);
            if n == 0 {
                if r != 15 {
                    break;
                }
                k += 16;
                continue;
            }
            k += r;
            if k > 63 {
                return None;
            }
            set(k, b.signed(n) as i16, flags);
            k += 1;
        }
        return Some(());
    }
    let ac = ac?;
    if s.high == 0 {
        if *run > 0 {
            *run -= 1;
            return Some(());
        }
        let mut k = s.from;
        while k <= s.to {
            let rs = b.symbol(ac)?;
            let (r, n) = ((rs >> 4) as u32, (rs & 15) as u32);
            if n == 0 {
                if r != 15 {
                    *run = (1 << r) - 1 + b.take(r) as u32;
                    break;
                }
                k += 16;
                continue;
            }
            k += r as usize;
            if k > 63 {
                return None;
            }
            set(k, (b.signed(n) << s.low) as i16, flags);
            k += 1;
        }
        return Some(());
    }
    // Refining: every number already known gets one more bit.
    let bit = 1i16 << s.low;
    let mut refine = |b: &mut Bits, k: usize| {
        if b.take(1) == 1
            && let Some(c) = block.get_mut(slot[k] as usize)
            && *c & bit == 0
        {
            *c += if *c >= 0 { bit } else { -bit };
        }
    };
    let mut k = s.from;
    let mut new = [(0usize, 0i16); 64];
    let mut count = 0;
    if *run == 0 {
        while k <= s.to {
            let rs = b.symbol(ac)?;
            let (mut r, n) = ((rs >> 4) as u32, rs & 15);
            let mut value = 0;
            if n == 0 {
                if r != 15 {
                    *run = (1 << r) + b.take(r) as u32;
                    break;
                }
            } else {
                value = if b.take(1) == 1 { bit } else { -bit };
            }
            while k <= s.to {
                let at = k;
                k += 1;
                if *flags >> at & 1 != 0 {
                    refine(b, at);
                } else {
                    if r == 0 {
                        if value != 0 {
                            new[count] = (at, value);
                            count += 1;
                        }
                        break;
                    }
                    r -= 1;
                }
            }
        }
    }
    if *run > 0 {
        while k <= s.to {
            if *flags >> k & 1 != 0 {
                refine(b, k);
            }
            k += 1;
        }
        *run -= 1;
    }
    for &(k, v) in &new[..count] {
        *flags |= 1 << k;
        if let Some(c) = block.get_mut(slot[k] as usize) {
            *c = v;
        }
    }
    Some(())
}

/// Turns the numbers of a part's blocks into pixels.
struct Made {
    nx: usize,
    ny: usize,
    /// What each number is multiplied with, by where it is in its block.
    q: [f32; 64],
    /// How much of each wave a pixel gets, for both directions.
    x: [[f32; 8]; 8],
    y: [[f32; 8]; 8],
}

impl Made {
    fn new(p: &Part, quant: &[i32; 64]) -> Made {
        let mut q = [0.0; 64];
        for (slot, z) in p.slot.iter().zip(ZIGZAG) {
            if *slot != LEFT_OUT {
                q[*slot as usize] = quant[z as usize] as f32;
            }
        }
        let waves = |n: usize| {
            std::array::from_fn(|i| {
                std::array::from_fn(|k| match k {
                    0 => 0.125f32.sqrt(),
                    k if k < n => 0.5 * ((2 * i + 1) as f32 * k as f32 * std::f32::consts::PI / (2 * n) as f32).cos(),
                    _ => 0.0,
                })
            })
        };
        Made { nx: p.nx, ny: p.ny, q, x: waves(p.nx), y: waves(p.ny) }
    }

    fn block(&self, c: &[i16], flags: u64, out: &mut [u8], stride: usize) {
        let (nx, ny) = (self.nx, self.ny);
        if flags <= 1 || (nx, ny) == (1, 1) {
            let v = (c[0] as f32 * self.q[0] / 8.0 + 128.5).clamp(0.0, 255.0) as u8;
            for y in 0..ny {
                out[y * stride..y * stride + nx].fill(v);
            }
        } else if (nx, ny) == (8, 8) {
            idct(c, &self.q, out, stride);
        } else {
            let mut t = [[0f32; 8]; 8];
            for y in 0..ny {
                for k in 0..ny {
                    let w = self.y[y][k];
                    for x in 0..nx {
                        t[y][x] += w * c[k * nx + x] as f32 * self.q[k * nx + x];
                    }
                }
            }
            for y in 0..ny {
                for x in 0..nx {
                    let v: f32 = (0..nx).map(|k| self.x[x][k] * t[y][k]).sum();
                    out[y * stride + x] = (v + 128.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn idct(c: &[i16], q: &[f32; 64], out: &mut [u8], stride: usize) {
    const C: [f32; 8] = [0.353_553_4, 0.490_392_6, 0.461_939_8, 0.415_734_8, 0.353_553_4, 0.277_785_1, 0.191_341_7, 0.097_545_16];
    type Row = [f32; 8];
    // Even and odd halves of an 8-point inverse cosine transform, on eight
    // lines at once.
    #[inline(always)]
    fn pass(v: &[Row; 8]) -> [Row; 8] {
        let mut o = [[0f32; 8]; 8];
        for i in 0..8 {
            let (a, b) = ((v[0][i] + v[4][i]) * C[4], (v[0][i] - v[4][i]) * C[4]);
            let (e, f) = (v[2][i] * C[2] + v[6][i] * C[6], v[2][i] * C[6] - v[6][i] * C[2]);
            let even = [a + e, b + f, b - f, a - e];
            let odd = [
                v[1][i] * C[1] + v[3][i] * C[3] + v[5][i] * C[5] + v[7][i] * C[7],
                v[1][i] * C[3] - v[3][i] * C[7] - v[5][i] * C[1] - v[7][i] * C[5],
                v[1][i] * C[5] - v[3][i] * C[1] + v[5][i] * C[7] + v[7][i] * C[3],
                v[1][i] * C[7] - v[3][i] * C[5] + v[5][i] * C[3] - v[7][i] * C[1],
            ];
            for k in 0..4 {
                o[k][i] = even[k] + odd[k];
                o[7 - k][i] = even[k] - odd[k];
            }
        }
        o
    }
    #[inline(always)]
    fn flip(v: &[Row; 8]) -> [Row; 8] {
        let mut o = [[0f32; 8]; 8];
        for y in 0..8 {
            for x in 0..8 {
                o[x][y] = v[y][x];
            }
        }
        o
    }
    let c: &[i16; 64] = c[..64].try_into().unwrap();
    let mut t = [[0f32; 8]; 8];
    for y in 0..8 {
        for x in 0..8 {
            t[y][x] = c[y * 8 + x] as f32 * q[y * 8 + x];
        }
    }
    let t = flip(&pass(&flip(&pass(&t))));
    for (y, row) in t.iter().enumerate() {
        let to: &mut [u8] = &mut out[y * stride..y * stride + 8];
        for x in 0..8 {
            to[x] = (row[x] + 128.5).clamp(0.0, 255.0) as u8;
        }
    }
}
