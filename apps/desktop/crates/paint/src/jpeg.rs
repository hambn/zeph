//! JPEG, baseline and progressive.

use crate::picture::{MAX_PIXELS, Picture};

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35,
    42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Default, Clone)]
struct Codes {
    /// Indexed by the next 16 bits: symbol and length.
    table: Vec<(u8, u8)>,
}

#[derive(Default)]
struct Part {
    id: u8,
    h: usize,
    v: usize,
    q: usize,
    /// Blocks per line and lines of blocks, padded to whole units.
    bw: usize,
    bh: usize,
    coef: Vec<i16>,
    dc: usize,
    ac: usize,
    pred: i32,
}

struct Bits<'a> {
    d: &'a [u8],
    i: usize,
    hold: u32,
    n: u32,
}

impl Bits<'_> {
    #[inline]
    fn fill(&mut self) {
        while self.n <= 24 {
            let mut b = self.d.get(self.i).copied().unwrap_or(0);
            if b == 0xff {
                if self.d.get(self.i + 1) == Some(&0) {
                    self.i += 2;
                } else {
                    b = 0; // a marker: feed zeros until the caller deals with it
                }
            } else {
                self.i += 1;
            }
            self.hold |= (b as u32) << (24 - self.n);
            self.n += 8;
        }
    }

    #[inline]
    fn take(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if self.n < n {
            self.fill();
        }
        let v = self.hold >> (32 - n);
        self.hold <<= n;
        self.n -= n;
        v as i32
    }

    #[inline]
    fn symbol(&mut self, c: &Codes) -> Option<u8> {
        if self.n < 16 {
            self.fill();
        }
        let (s, l) = *c.table.get((self.hold >> 16) as usize)?;
        if l == 0 {
            return None;
        }
        self.hold <<= l;
        self.n -= l as u32;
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

pub fn dimensions(d: &[u8]) -> Option<(usize, usize)> {
    let mut i = 2;
    loop {
        let m = *d.get(i + 1)?;
        if matches!(m, 0xc0..=0xc2) {
            return Some((word(d, i + 7)?, word(d, i + 5)?));
        }
        i += if m == 0xff { 1 } else { 2 + word(d, i + 2)? };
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
    find().unwrap_or(1)
}

pub fn decode(d: &[u8]) -> Option<Picture> {
    let mut quant = [[1i32; 64]; 4];
    let mut codes: [Codes; 8] = Default::default();
    let mut parts: Vec<Part> = Vec::new();
    let (mut w, mut h, mut restart, mut progressive, mut turn) = (0, 0, 0, false, 1);
    let (mut hmax, mut vmax) = (1, 1);
    let mut adobe = None;
    let mut i = 2;
    while i + 4 <= d.len() {
        if d[i] != 0xff {
            i += 1;
            continue;
        }
        let m = d[i + 1];
        if m == 0xff || m == 0 || (0xd0..=0xd8).contains(&m) {
            i += if m == 0xff { 1 } else { 2 };
            continue;
        }
        if m == 0xd9 {
            break;
        }
        let len = word(d, i + 2)?;
        let b = d.get(i + 4..i + 2 + len)?;
        i += 2 + len;
        match m {
            0xe1 if b.starts_with(b"Exif") => turn = orientation(b),
            0xee if b.starts_with(b"Adobe") => adobe = b.get(11).copied(),
            0xdb => {
                let mut k = 0;
                while k < b.len() {
                    let (wide, id) = (b[k] >> 4 != 0, (b[k] & 3) as usize);
                    k += 1;
                    for z in ZIGZAG {
                        quant[id][z as usize] = if wide { word(b, k)? as i32 } else { *b.get(k)? as i32 };
                        k += if wide { 2 } else { 1 };
                    }
                }
            }
            0xc4 => {
                let mut k = 0;
                while k + 17 <= b.len() {
                    let id = ((b[k] >> 4 & 1) * 4 + (b[k] & 3)) as usize;
                    let counts = &b[k + 1..k + 17];
                    k += 17;
                    let mut t = vec![(0u8, 0u8); 1 << 16];
                    let mut code = 0usize;
                    for (l, &n) in counts.iter().enumerate() {
                        for _ in 0..n {
                            let s = *b.get(k)?;
                            k += 1;
                            let step = 1 << (15 - l);
                            t.get_mut(code..code + step)?.fill((s, l as u8 + 1));
                            code += step;
                        }
                    }
                    codes[id].table = t;
                }
            }
            0xc0..=0xc2 => {
                progressive = m == 0xc2;
                (h, w) = (word(b, 1)?, word(b, 3)?);
                if w == 0 || h == 0 || w * h > MAX_PIXELS || !parts.is_empty() {
                    return None;
                }
                for c in b.get(6..)?.as_chunks::<3>().0 {
                    let (ch, cv) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if ch == 0 || cv == 0 || ch > 4 || cv > 4 {
                        return None;
                    }
                    parts.push(Part { id: c[0], h: ch, v: cv, q: (c[2] & 3) as usize, ..Default::default() });
                }
                hmax = parts.iter().map(|p| p.h).max()?;
                vmax = parts.iter().map(|p| p.v).max()?;
                for p in &mut parts {
                    p.bw = w.div_ceil(8 * hmax) * p.h;
                    p.bh = h.div_ceil(8 * vmax) * p.v;
                    p.coef = vec![0; p.bw * p.bh * 64];
                }
            }
            0xc3 | 0xc5..=0xcf => return None,
            0xdd => restart = word(b, 0)?,
            0xda => {
                let n = b[0] as usize;
                let mut scan = Vec::new();
                for c in b.get(1..1 + n * 2)?.as_chunks::<2>().0 {
                    let k = parts.iter().position(|p| p.id == c[0])?;
                    parts[k].dc = (c[1] >> 4 & 3) as usize;
                    parts[k].ac = 4 + (c[1] & 3) as usize;
                    scan.push(k);
                }
                let t = b.get(1 + n * 2..4 + n * 2)?;
                let spec = Scan { from: t[0] as usize, to: (t[1] as usize).min(63), high: (t[2] >> 4) as u32, low: (t[2] & 15) as u32, progressive };
                i = scan_data(d, i, &mut parts, &scan, &codes, &spec, restart, (w, h, hmax, vmax));
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        return None;
    }
    // Each component becomes a plane, then the planes become pixels.
    let planes: Vec<(Vec<u8>, usize)> = parts
        .iter_mut()
        .map(|p| {
            let stride = p.bw * 8;
            let mut out = vec![0u8; stride * p.bh * 8];
            for by in 0..p.bh {
                for bx in 0..p.bw {
                    let k = (by * p.bw + bx) * 64;
                    idct(&p.coef[k..k + 64], &quant[p.q], &mut out[by * 8 * stride + bx * 8..], stride);
                }
            }
            p.coef = Vec::new();
            (out, stride)
        })
        .collect();
    let mut out = Picture::new(w, h);
    let clamp = |v: i32| v.clamp(0, 255) as u32;
    for y in 0..h {
        for x in 0..w {
            let s = |c: usize| {
                let p = &parts[c];
                planes[c].0[(y * p.v / vmax) * planes[c].1 + x * p.h / hmax] as i32
            };
            let rgb = |yy: i32, cb: i32, cr: i32| {
                let (cb, cr) = (cb - 128, cr - 128);
                (
                    clamp(yy + ((91881 * cr + 32768) >> 16)),
                    clamp(yy - ((22554 * cb + 46802 * cr + 32768) >> 16)),
                    clamp(yy + ((116130 * cb + 32768) >> 16)),
                )
            };
            let (r, g, b) = match parts.len() {
                1 => {
                    let v = s(0) as u32;
                    (v, v, v)
                }
                3 if adobe == Some(0) => (s(0) as u32, s(1) as u32, s(2) as u32),
                3 => rgb(s(0), s(1), s(2)),
                4 => {
                    let k = s(3) as u32;
                    let (c, m, y) = if adobe == Some(2) { rgb(s(0), s(1), s(2)) } else { (s(0) as u32, s(1) as u32, s(2) as u32) };
                    (c * k / 255, m * k / 255, y * k / 255)
                }
                _ => return None,
            };
            out.px[y * w + x] = 0xff00_0000 | r << 16 | g << 8 | b;
        }
    }
    Some(turned(out, turn))
}

fn turned(p: Picture, turn: u32) -> Picture {
    if !(2..=8).contains(&turn) {
        return p;
    }
    let (w, h) = if turn >= 5 { (p.h, p.w) } else { (p.w, p.h) };
    let mut out = Picture::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match turn {
                2 => (p.w - 1 - x, y),
                3 => (p.w - 1 - x, p.h - 1 - y),
                4 => (x, p.h - 1 - y),
                5 => (y, x),
                6 => (y, p.h - 1 - x),
                7 => (p.w - 1 - y, p.h - 1 - x),
                _ => (p.w - 1 - y, x),
            };
            out.px[y * w + x] = p.px[sy * p.w + sx];
        }
    }
    out
}

struct Scan {
    from: usize,
    to: usize,
    high: u32,
    low: u32,
    progressive: bool,
}

#[allow(clippy::too_many_arguments)]
fn scan_data(
    d: &[u8],
    start: usize,
    parts: &mut [Part],
    scan: &[usize],
    codes: &[Codes; 8],
    s: &Scan,
    restart: usize,
    (w, h, hmax, vmax): (usize, usize, usize, usize),
) -> usize {
    let mut b = Bits { d, i: start, hold: 0, n: 0 };
    let mut run = 0u32;
    for k in scan {
        parts[*k].pred = 0;
    }
    // A scan of one component covers only the blocks that hold picture.
    let single = (scan.len() == 1).then(|| {
        let p = &parts[scan[0]];
        ((w * p.h).div_ceil(8 * hmax), (h * p.v).div_ceil(8 * vmax))
    });
    let (uw, uh) = single.unwrap_or((w.div_ceil(8 * hmax), h.div_ceil(8 * vmax)));
    let mut left = restart;
    'units: for u in 0..uw * uh {
        if restart > 0 {
            if left == 0 {
                b.hold = 0;
                b.n = 0;
                while b.i + 1 < d.len() && !(d[b.i] == 0xff && (0xd0..=0xd7).contains(&d[b.i + 1])) {
                    if d[b.i] == 0xff && d[b.i + 1] != 0 && d[b.i + 1] != 0xff {
                        break 'units;
                    }
                    b.i += 1;
                }
                b.i += 2;
                run = 0;
                for k in scan {
                    parts[*k].pred = 0;
                }
                left = restart;
            }
            left -= 1;
        }
        let (ux, uy) = (u % uw, u / uw);
        for &k in scan {
            let p = &mut parts[k];
            let (bh, bv) = if single.is_some() { (1, 1) } else { (p.h, p.v) };
            for v in 0..bv {
                for x in 0..bh {
                    let at = ((uy * bv + v) * p.bw + ux * bh + x) * 64;
                    let (dc, ac) = (&codes[p.dc], &codes[p.ac]);
                    let Some(block) = p.coef.get_mut(at..at + 64) else { break 'units };
                    if read_block(&mut b, block, &mut p.pred, dc, ac, s, &mut run).is_none() {
                        break 'units;
                    }
                }
            }
        }
    }
    // Leave at the next marker.
    let mut i = b.i.min(d.len());
    while i + 1 < d.len() && !(d[i] == 0xff && d[i + 1] != 0 && !(0xd0..=0xd7).contains(&d[i + 1])) {
        i += 1;
    }
    i
}

fn read_block(b: &mut Bits, block: &mut [i16], pred: &mut i32, dc: &Codes, ac: &Codes, s: &Scan, run: &mut u32) -> Option<()> {
    if !s.progressive {
        let n = b.symbol(dc)? as u32;
        *pred += b.signed(n.min(16));
        block[0] = *pred as i16;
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
            *block.get_mut(*ZIGZAG.get(k)? as usize)? = b.signed(n) as i16;
            k += 1;
        }
        return Some(());
    }
    if s.from == 0 {
        if s.high == 0 {
            let n = b.symbol(dc)? as u32;
            *pred += b.signed(n.min(16));
            block[0] = (*pred << s.low) as i16;
        } else if b.take(1) == 1 {
            block[0] |= 1 << s.low;
        }
        return Some(());
    }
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
            block[*ZIGZAG.get(k)? as usize] = (b.signed(n) << s.low) as i16;
            k += 1;
        }
        return Some(());
    }
    // Refining: every coefficient already known gets one more bit.
    let bit = 1i16 << s.low;
    let refine = |b: &mut Bits, c: &mut i16| {
        if b.take(1) == 1 && *c & bit == 0 {
            *c += if *c >= 0 { bit } else { -bit };
        }
    };
    let mut k = s.from;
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
                let c = &mut block[ZIGZAG[k] as usize];
                k += 1;
                if *c != 0 {
                    refine(b, c);
                } else {
                    if r == 0 {
                        if value != 0 {
                            *c = value;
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
            let c = &mut block[ZIGZAG[k] as usize];
            if *c != 0 {
                refine(b, c);
            }
            k += 1;
        }
        *run -= 1;
    }
    Some(())
}

fn idct(c: &[i16], q: &[i32; 64], out: &mut [u8], stride: usize) {
    // Even and odd halves of an 8-point inverse cosine transform.
    fn pass(v: [f32; 8]) -> [f32; 8] {
        const C: [f32; 8] = [0.353_553_4, 0.490_392_6, 0.461_939_8, 0.415_734_8, 0.353_553_4, 0.277_785_1, 0.191_341_7, 0.097_545_16];
        let (a, b) = ((v[0] + v[4]) * C[4], (v[0] - v[4]) * C[4]);
        let (e, f) = (v[2] * C[2] + v[6] * C[6], v[2] * C[6] - v[6] * C[2]);
        let even = [a + e, b + f, b - f, a - e];
        let odd = [
            v[1] * C[1] + v[3] * C[3] + v[5] * C[5] + v[7] * C[7],
            v[1] * C[3] - v[3] * C[7] - v[5] * C[1] - v[7] * C[5],
            v[1] * C[5] - v[3] * C[1] + v[5] * C[7] + v[7] * C[3],
            v[1] * C[7] - v[3] * C[5] + v[5] * C[3] - v[7] * C[1],
        ];
        std::array::from_fn(|i| if i < 4 { even[i] + odd[i] } else { even[7 - i] - odd[7 - i] })
    }
    if c[1..].iter().all(|v| *v == 0) {
        let v = (c[0] as f32 * q[0] as f32 / 8.0 + 128.5).clamp(0.0, 255.0) as u8;
        for y in 0..8 {
            out[y * stride..y * stride + 8].fill(v);
        }
        return;
    }
    let mut t = [[0f32; 8]; 8];
    for x in 0..8 {
        let col = pass(std::array::from_fn(|y| c[y * 8 + x] as f32 * q[y * 8 + x] as f32));
        for y in 0..8 {
            t[y][x] = col[y];
        }
    }
    for (y, row) in t.iter().enumerate() {
        for (x, v) in pass(*row).iter().enumerate() {
            out[y * stride + x] = (v + 128.5).clamp(0.0, 255.0) as u8;
        }
    }
}
