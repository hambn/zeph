//! Reads the lossy pictures of WebP, which are single frames of a VP8 film.

use super::tables::*;
use crate::shrink::Ask;

/// Reads yes and no, each with how likely a no was.
struct Bits<'a> {
    d: &'a [u8],
    hold: u64,
    /// How many bits of `hold` come after the eight that are looked at.
    n: i32,
    range: u32,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, hold: 0, n: -8, range: 255 }
    }

    #[cold]
    fn fill(&mut self) {
        while self.n <= 40 {
            let b = self.d.split_off_first().copied().unwrap_or(0);
            self.hold = self.hold << 8 | b as u64;
            self.n += 8;
        }
    }

    #[inline(always)]
    fn bit(&mut self, p: u8) -> bool {
        if self.n < 0 {
            self.fill();
        }
        let split = 1 + ((self.range - 1) * p as u32 >> 8);
        let big = (split as u64) << self.n;
        let yes = self.hold >= big;
        if yes {
            self.hold -= big;
            self.range -= split;
        } else {
            self.range = split;
        }
        let up = self.range.leading_zeros() - 24;
        self.range <<= up;
        self.n -= up as i32;
        yes
    }

    fn num(&mut self, n: u32) -> i32 {
        (0..n).fold(0, |v, _| v << 1 | self.bit(128) as i32)
    }

    /// One that is there only when a bit says so, with its sign.
    fn maybe(&mut self, n: u32) -> i32 {
        if !self.bit(128) {
            return 0;
        }
        let v = self.num(n);
        if self.bit(128) { -v } else { v }
    }
}

/// How a square is guessed from what is around it.
const DC_: u8 = 0;
const TM: u8 = 1;
const VE: u8 = 2;
const HE: u8 = 3;
/// Each small square has its own way.
const SMALL: u8 = 10;

/// What a block of numbers is multiplied by: the first one and the others.
type Steps = [i32; 2];

#[derive(Clone, Copy, Default)]
struct Kind {
    y: Steps,
    y2: Steps,
    uv: Steps,
    /// How strongly edges are smoothed, for whole squares and small ones.
    smooth: [u8; 2],
}

/// How the edges of one square are smoothed.
#[derive(Clone, Copy, Default)]
struct Edge {
    level: u8,
    inside: bool,
}

pub struct Frame<'a> {
    pub w: usize,
    pub h: usize,
    bits: Bits<'a>,
    parts: Vec<Bits<'a>>,
    kinds: [Kind; 4],
    /// How likely each kind is, when the squares say which they are.
    which: Option<[u8; 3]>,
    chances: [u8; 1056],
    skips: Option<u8>,
    simple: bool,
    sharp: u8,
}

const ZIGZAG: [u8; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const BANDS: [u8; 17] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 0];

/// The size of a picture, from its first ten bytes.
pub fn measure(d: &[u8]) -> Option<(usize, usize)> {
    let n = |i: usize| (d[i] as usize | (d[i + 1] as usize) << 8) & 0x3fff;
    (d.len() >= 10 && d[0] & 1 == 0 && d[3..6] == [0x9d, 1, 0x2a]).then(|| (n(6), n(8)))
}

impl<'a> Frame<'a> {
    pub fn new(d: &'a [u8]) -> Option<Frame<'a>> {
        let (w, h) = measure(d)?;
        let first = (d[0] as usize | (d[1] as usize) << 8 | (d[2] as usize) << 16) >> 5;
        let (head, mut rest) = d[10..].split_at_checked(first)?;
        let mut b = Bits::new(head);
        b.num(2);
        let (mut which, mut whole, mut steps, mut levels) = (None, false, [0; 4], [0; 4]);
        let many = b.bit(128);
        if many {
            let map = b.bit(128);
            if b.bit(128) {
                whole = b.bit(128);
                steps = std::array::from_fn(|_| b.maybe(7));
                levels = std::array::from_fn(|_| b.maybe(6));
            }
            if map {
                which = Some(std::array::from_fn(|_| if b.bit(128) { b.num(8) as u8 } else { 255 }));
            }
        }
        let simple = b.bit(128);
        let level = b.num(6);
        let sharp = b.num(3) as u8;
        let (mut whole_more, mut small_more) = (0, 0);
        if b.bit(128) && b.bit(128) {
            let all: [i32; 8] = std::array::from_fn(|_| b.maybe(6));
            (whole_more, small_more) = (all[0], all[4]);
        }
        let count = 1 << b.num(2);
        let step = b.num(7);
        let more: [i32; 5] = std::array::from_fn(|_| b.maybe(4));
        let kinds = std::array::from_fn(|i| {
            let (q, l) = match (many, whole) {
                (true, true) => (steps[i], levels[i]),
                _ => (step + steps[i], level + levels[i]),
            };
            let at = |more: i32| (q + more).clamp(0, 127) as usize;
            let l = l.clamp(0, 63);
            Kind {
                y: [DC[at(more[0])] as i32, AC[at(0)] as i32],
                y2: [DC[at(more[1])] as i32 * 2, (AC[at(more[2])] as i32 * 155 / 100).max(8)],
                uv: [(DC[at(more[3])] as i32).min(132), AC[at(more[4])] as i32],
                smooth: [(l + whole_more).clamp(0, 63) as u8, (l + whole_more + small_more).clamp(0, 63) as u8],
            }
        });
        b.bit(128);
        let mut chances = CHANCES;
        for (c, p) in chances.iter_mut().zip(CHANGES) {
            if b.bit(p) {
                *c = b.num(8) as u8;
            }
        }
        let skips = b.bit(128).then(|| b.num(8) as u8);
        let sizes = rest.split_off(..3 * (count - 1))?;
        let mut parts = Vec::with_capacity(count);
        for s in sizes.as_chunks::<3>().0 {
            let n = (s[0] as usize | (s[1] as usize) << 8 | (s[2] as usize) << 16).min(rest.len());
            parts.push(Bits::new(rest.split_off(..n)?));
        }
        parts.push(Bits::new(rest));
        Some(Frame { w, h, bits: b, parts, kinds, which, chances, skips, simple, sharp })
    }

    /// Unpack it and hand on the rows that are asked for, until `to` has
    /// enough. Only what lies between those is made of colours.
    pub fn rows(mut self, ask: &Ask, to: &mut dyn FnMut(usize, &mut [u32]) -> bool) {
        let (x0, x1, y0, y1) = ask.reach(self.w, self.h);
        let (mw, mh) = (self.w.div_ceil(16), self.h.div_ceil(16));
        let mut band = Band::new(mw);
        // What was found out about the squares above and on the left.
        let (mut above, mut left) = (vec![[0u8; 9]; mw], [0u8; 9]);
        let (mut ways, mut ways_left) = (vec![DC_; mw * 4], [DC_; 4]);
        let mut edges = vec![Edge::default(); mw];
        let mut px = vec![0; self.w];
        let mut next = y0;
        for my in 0..mh {
            left.fill(0);
            ways_left.fill(DC_);
            band.begin(my);
            let part = my % self.parts.len();
            for mx in 0..mw {
                let b = &mut self.bits;
                let kind = match self.which {
                    Some(p) if b.bit(p[0]) => 2 + b.bit(p[2]) as usize,
                    Some(p) => b.bit(p[1]) as usize,
                    None => 0,
                };
                let kind = self.kinds[kind];
                let skip = self.skips.is_some_and(|p| b.bit(p));
                let mut small = [DC_; 16];
                let up = &mut ways[mx * 4..][..4];
                let y = if b.bit(145) {
                    let y = if b.bit(156) { [HE, TM][b.bit(128) as usize] } else { [DC_, VE][b.bit(163) as usize] };
                    up.fill(y);
                    ways_left.fill(y);
                    y
                } else {
                    for i in 0..16 {
                        let (c, r) = (i % 4, i / 4);
                        let way = small_way(b, up[c], ways_left[r]);
                        (up[c], ways_left[r], small[i]) = (way, way, way);
                    }
                    SMALL
                };
                let uv = if !b.bit(142) {
                    DC_
                } else if !b.bit(114) {
                    VE
                } else {
                    [HE, TM][b.bit(183) as usize]
                };
                let mut there = [0u8; 25];
                let mut coeffs = [0i16; 25 * 16];
                let mut any = false;
                if skip {
                    let keep = y == SMALL;
                    for a in [&mut above[mx], &mut left] {
                        a[..8].fill(0);
                        a[8] *= keep as u8;
                    }
                } else {
                    let b = &mut self.parts[part];
                    any = numbers(b, &self.chances, &kind, y != SMALL, &mut above[mx], &mut left, &mut coeffs, &mut there);
                }
                edges[mx] = Edge { level: kind.smooth[(y == SMALL) as usize], inside: any || y == SMALL };
                band.square(mx, my, y, &small, uv, &coeffs, &there);
            }
            band.keep();
            band.smooth(&edges, self.simple, self.sharp, my);
            let end = if my + 1 == mh { self.h } else { my * 16 + 8 };
            while next < end.min(y1) {
                band.colours(next, my, [(self.w - 1) / 2, (self.h - 1) / 2], x0, &mut px[x0..x1]);
                if !to(next, &mut px) {
                    return;
                }
                next += 1;
            }
            if next >= y1 {
                return;
            }
            band.slide();
        }
    }
}

fn small_way(b: &mut Bits, up: u8, left: u8) -> u8 {
    let p = &WAYS[(up as usize * 10 + left as usize) * 9..][..9];
    if !b.bit(p[0]) {
        DC_
    } else if !b.bit(p[1]) {
        TM
    } else if !b.bit(p[2]) {
        VE
    } else if !b.bit(p[3]) {
        if !b.bit(p[4]) { HE } else { 5 + b.bit(p[5]) as u8 }
    } else if !b.bit(p[6]) {
        4
    } else if !b.bit(p[7]) {
        7
    } else {
        8 + b.bit(p[8]) as u8
    }
}

/// Read the numbers of all blocks of a square, and turn those of the first
/// kind into what the others begin with. Whether there were any.
#[allow(clippy::too_many_arguments)]
fn numbers(b: &mut Bits, chances: &[u8; 1056], kind: &Kind, two: bool, up: &mut [u8; 9], left: &mut [u8; 9], out: &mut [i16; 400], there: &mut [u8; 25]) -> bool {
    let mut any = false;
    let mut one = |up: &mut u8, left: &mut u8, sort: usize, steps: &Steps, i: usize, first: usize| {
        let n = block(b, chances[sort * 264..].first_chunk().unwrap(), (*up + *left) as usize, first, steps, out[i * 16..].first_chunk_mut().unwrap());
        let came = n > first;
        (*up, *left) = (came as u8, came as u8);
        any |= came;
        there[i] = if came { n as u8 } else { 0 };
    };
    if two {
        one(&mut up[8], &mut left[8], 1, &kind.y2, 24, 0);
    }
    for i in 0..16 {
        one(&mut up[i % 4], &mut left[i / 4], if two { 0 } else { 3 }, &kind.y, i, two as usize);
    }
    for i in 0..8 {
        let at = 4 + i / 4 * 2;
        one(&mut up[at + i % 2], &mut left[at + i % 4 / 2], 2, &kind.uv, 16 + i, 0);
    }
    if two && there[24] > 0 {
        let (rest, y2) = out.split_at_mut(384);
        let firsts = unmix(y2.first_chunk().unwrap());
        for (i, v) in firsts.into_iter().enumerate() {
            rest[i * 16] = v;
            there[i] = there[i].max((v != 0) as u8);
        }
    }
    any
}

/// One block of up to sixteen numbers, and where it ended.
fn block(b: &mut Bits, chances: &[u8; 264], near: usize, first: usize, steps: &Steps, out: &mut [i16; 16]) -> usize {
    let at = |i: usize, near: usize| &chances[(BANDS[i] as usize * 3 + near) * 11..][..11];
    let mut i = first;
    let mut p = at(i, near);
    if !b.bit(p[0]) {
        return i;
    }
    loop {
        while !b.bit(p[1]) {
            i += 1;
            if i == 16 {
                return 16;
            }
            p = at(i, 0);
        }
        let (v, near) = if b.bit(p[2]) { (large(b, p), 2) } else { (1, 1) };
        let v = v * steps[(i > 0) as usize];
        out[ZIGZAG[i] as usize] = if b.bit(128) { -v } else { v } as i16;
        i += 1;
        if i == 16 {
            return 16;
        }
        p = at(i, near);
        if !b.bit(p[0]) {
            return i;
        }
    }
}

fn large(b: &mut Bits, p: &[u8]) -> i32 {
    if !b.bit(p[3]) {
        return if !b.bit(p[4]) { 2 } else { 3 + b.bit(p[5]) as i32 };
    }
    let (from, more): (i32, &[u8]) = if !b.bit(p[6]) {
        if !b.bit(p[7]) { (5, &[159]) } else { (7, &[165, 145]) }
    } else if !b.bit(p[8]) {
        if !b.bit(p[9]) { (11, &[173, 148, 140]) } else { (19, &[176, 155, 140, 135]) }
    } else if !b.bit(p[10]) {
        (35, &[180, 157, 141, 134, 130])
    } else {
        (67, &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129])
    };
    from + more.iter().fold(0, |v, p| v << 1 | b.bit(*p) as i32)
}

/// The first numbers of the sixteen blocks, which were packed once more.
fn unmix(d: &[i16; 16]) -> [i16; 16] {
    let mut t = [0i32; 16];
    for i in 0..4 {
        let v = |k: usize| d[k * 4 + i] as i32;
        let (a, b, c, d) = (v(0) + v(3), v(1) + v(2), v(1) - v(2), v(0) - v(3));
        (t[i], t[4 + i], t[8 + i], t[12 + i]) = (a + b, c + d, a - b, d - c);
    }
    let mut out = [0; 16];
    for (o, t) in out.as_chunks_mut::<4>().0.iter_mut().zip(t.as_chunks::<4>().0) {
        let (a, b, c, d) = (t[0] + t[3], t[1] + t[2], t[1] - t[2], t[0] - t[3]);
        *o = [a + b, c + d, a - b, d - c].map(|v| (v + 3 >> 3) as i16);
    }
    out
}

/// Sixteen rows of squares and the sixteen above them, before they are made
/// of colours.
struct Band {
    mw: usize,
    y: Vec<u8>,
    uv: [Vec<u8>; 2],
    /// The lowest row of the squares above, before it was smoothed.
    up: Vec<u8>,
    up_uv: [Vec<u8>; 2],
    next: Vec<u8>,
    next_uv: [Vec<u8>; 2],
}

/// How wide the place is where a square is put together. The row above it and
/// the column on its left are there too.
const W: usize = 32;

impl Band {
    fn new(mw: usize) -> Band {
        let uv = || [vec![0; mw * 8 * 16], vec![0; mw * 8 * 16]];
        let line = || [vec![127; mw * 8], vec![127; mw * 8]];
        Band { mw, y: vec![0; mw * 16 * 32], uv: uv(), up: vec![127; mw * 16], up_uv: line(), next: vec![127; mw * 16], next_uv: line() }
    }

    fn begin(&mut self, my: usize) {
        if my > 0 {
            std::mem::swap(&mut self.up, &mut self.next);
            std::mem::swap(&mut self.up_uv, &mut self.next_uv);
        }
    }

    /// Keep the lowest row for the squares below.
    fn keep(&mut self) {
        let w = self.mw * 16;
        self.next.copy_from_slice(&self.y[w * 31..]);
        for i in 0..2 {
            self.next_uv[i].copy_from_slice(&self.uv[i][w / 2 * 15..]);
        }
    }

    fn slide(&mut self) {
        let w = self.mw * 16;
        self.y.copy_within(w * 16.., 0);
        self.uv.iter_mut().for_each(|p| p.copy_within(w / 2 * 8.., 0));
    }

    #[allow(clippy::too_many_arguments)]
    fn square(&mut self, mx: usize, my: usize, y: u8, small: &[u8; 16], uv: u8, coeffs: &[i16; 400], there: &[u8; 25]) {
        let mut t = [0u8; W * 17];
        let stride = self.mw * 16;
        around::<16>(&mut t, &self.up, &self.y[stride * 16..], stride, mx, my);
        let right = match (my, mx + 1 < self.mw) {
            (0, _) => [127; 4],
            (_, true) => *self.up[mx * 16 + 16..].first_chunk().unwrap(),
            _ => [self.up[mx * 16 + 15]; 4],
        };
        for r in [0, 4, 8, 12] {
            t[r * W + 17..][..4].copy_from_slice(&right);
        }
        if y != SMALL {
            whole::<16>(&mut t, y, mx > 0, my > 0);
        }
        for i in 0..16 {
            let at = (i / 4 * 4 + 1) * W + i % 4 * 4 + 1;
            if y == SMALL {
                guess(&mut t, at, small[i]);
            }
            add(&mut t, at, coeffs[i * 16..].first_chunk().unwrap(), there[i]);
        }
        for (r, row) in t[W..].chunks_exact(W).enumerate() {
            self.y[(16 + r) * stride + mx * 16..][..16].copy_from_slice(&row[1..17]);
        }
        let stride = stride / 2;
        for p in 0..2 {
            around::<8>(&mut t, &self.up_uv[p], &self.uv[p][stride * 8..], stride, mx, my);
            whole::<8>(&mut t, uv, mx > 0, my > 0);
            for i in 0..4 {
                let k = 16 + p * 4 + i;
                add(&mut t, (i / 2 * 4 + 1) * W + i % 2 * 4 + 1, coeffs[k * 16..].first_chunk().unwrap(), there[k]);
            }
            for r in 0..8 {
                self.uv[p][(8 + r) * stride + mx * 8..][..8].copy_from_slice(&t[(r + 1) * W + 1..][..8]);
            }
        }
    }

    /// Make the edges between squares less visible.
    fn smooth(&mut self, edges: &[Edge], simple: bool, sharp: u8, my: usize) {
        let w = self.mw * 16;
        for (mx, e) in edges.iter().enumerate().filter(|(_, e)| e.level > 0) {
            let l = e.level;
            let mut inside = l;
            if sharp > 0 {
                inside = (inside >> if sharp > 4 { 2 } else { 1 }).min(9 - sharp);
            }
            let inside = inside.max(1);
            let small = Limits { edge: (l as i32) * 2 + inside as i32, inside: inside as i32, lively: (l >= 40) as i32 + (l >= 15) as i32 };
            let large = Limits { edge: small.edge + 4, ..small };
            let y = 16 * w + mx * 16;
            if simple {
                if mx > 0 {
                    (0..16).for_each(|i| plain(&mut self.y, y + i * w, 1, &large));
                }
                if e.inside {
                    [4, 8, 12].iter().for_each(|c| (0..16).for_each(|i| plain(&mut self.y, y + i * w + c, 1, &small)));
                }
                if my > 0 {
                    (0..16).for_each(|i| plain(&mut self.y, y + i, w, &large));
                }
                if e.inside {
                    [4, 8, 12].iter().for_each(|r| (0..16).for_each(|i| plain(&mut self.y, y + r * w + i, w, &small)));
                }
                continue;
            }
            let uw = w / 2;
            let uv = 8 * uw + mx * 8;
            if mx > 0 {
                edge::<true>(&mut self.y, y, 1, w, 16, &large);
                self.uv.iter_mut().for_each(|p| edge::<true>(p, uv, 1, uw, 8, &large));
            }
            if e.inside {
                [4, 8, 12].iter().for_each(|c| edge::<false>(&mut self.y, y + c, 1, w, 16, &small));
                self.uv.iter_mut().for_each(|p| edge::<false>(p, uv + 4, 1, uw, 8, &small));
            }
            if my > 0 {
                edge::<true>(&mut self.y, y, w, 1, 16, &large);
                self.uv.iter_mut().for_each(|p| edge::<true>(p, uv, uw, 1, 8, &large));
            }
            if e.inside {
                [4, 8, 12].iter().for_each(|r| edge::<false>(&mut self.y, y + r * w, w, 1, 16, &small));
                self.uv.iter_mut().for_each(|p| edge::<false>(p, uv + 4 * uw, uw, 1, 8, &small));
            }
        }
    }

    /// Row `y` of the picture from column `x0` on. There is one colour for
    /// every four pixels, so those between are mixed.
    fn colours(&self, y: usize, my: usize, last: [usize; 2], x0: usize, out: &mut [u32]) {
        let w = self.mw * 16;
        let row = &self.y[(y + 16 - my * 16) * w + x0..][..out.len()];
        let far = if y % 2 == 0 { (y / 2).saturating_sub(1) } else { (y / 2 + 1).min(last[1]) };
        let line = |p: &'_ Vec<u8>, r: usize, x: usize| p[(r + 8 - my * 8) * (w / 2) + x] as i32;
        let both = |x: usize| self.uv.each_ref().map(|p| line(p, y / 2, x) * 3 + line(p, far, x));
        // Every pixel lies between two columns of colour, and nearer to one.
        let mut k = x0 / 2;
        let mut here = both(k);
        let mut before = both(k.saturating_sub(1));
        let mut after = both((k + 1).min(last[0]));
        for (x, (o, y)) in (x0..).zip(out.iter_mut().zip(row)) {
            if x / 2 != k {
                k = x / 2;
                (before, here, after) = (here, after, both((k + 1).min(last[0])));
            }
            let side = if x % 2 == 0 { &before } else { &after };
            *o = colour(*y as i32, (here[0] * 3 + side[0] + 8) >> 4, (here[1] * 3 + side[1] + 8) >> 4);
        }
    }
}

fn colour(y: i32, u: i32, v: i32) -> u32 {
    let y = (y - 16) * 76309;
    let (u, v) = (u - 128, v - 128);
    let c = |n: i32| (n + 32768 >> 16).clamp(0, 255) as u32;
    0xff000000 | c(y + 104597 * v) << 16 | c(y - 25675 * u - 53279 * v) << 8 | c(y + 132201 * u)
}

/// Put the row above, the column on the left and the corner in their places.
fn around<const N: usize>(t: &mut [u8; W * 17], up: &[u8], rows: &[u8], stride: usize, mx: usize, my: usize) {
    t[1..=N].copy_from_slice(&up[mx * N..][..N]);
    t[0] = match (mx, my) {
        (_, 0) => 127,
        (0, _) => 129,
        _ => up[mx * N - 1],
    };
    for r in 0..N {
        t[(r + 1) * W] = if mx == 0 { 129 } else { rows[r * stride + mx * N - 1] };
    }
}

fn whole<const N: usize>(t: &mut [u8; W * 17], way: u8, left: bool, up: bool) {
    let above: [u8; N] = *t[1..].first_chunk().unwrap();
    let corner = t[0] as i32;
    let dc = || {
        let a: u32 = above.iter().map(|v| *v as u32).sum();
        let l: u32 = (1..=N).map(|r| t[r * W] as u32).sum();
        let n = N as u32;
        match (left, up) {
            (true, true) => (a + l + n) / (2 * n),
            (true, _) => (l + n / 2) / n,
            (_, true) => (a + n / 2) / n,
            _ => 128,
        }
    };
    let dc = if way == DC_ { dc() as u8 } else { 0 };
    for row in t[W..].chunks_exact_mut(W).take(N) {
        let l = row[0];
        let row: &mut [u8; N] = row[1..].first_chunk_mut().unwrap();
        match way {
            DC_ => row.fill(dc),
            VE => *row = above,
            HE => row.fill(l),
            _ => row.iter_mut().zip(above).for_each(|(o, a)| *o = (a as i32 + l as i32 - corner).clamp(0, 255) as u8),
        }
    }
}

/// Guess a small square from the thirteen pixels around it.
fn guess(t: &mut [u8; W * 17], at: usize, way: u8) {
    let up = at - W;
    // From the lowest on the left over the corner to the last above.
    let e: [u32; 13] = std::array::from_fn(|i| if i < 4 { t[at + (3 - i) * W - 1] } else { t[up + i - 5] } as u32);
    let three = |i: usize| ((e[i - 1] + 2 * e[i] + e[i + 1] + 2) >> 2) as u8;
    let two = |i: usize| ((e[i] + e[i + 1] + 1) >> 1) as u8;
    let mut put = |f: &dyn Fn(usize, usize) -> u8| {
        for r in 0..4 {
            for c in 0..4 {
                t[at + r * W + c] = f(r, c);
            }
        }
    };
    match way {
        DC_ => {
            let v = ((e[..4].iter().sum::<u32>() + e[5..9].iter().sum::<u32>() + 4) >> 3) as u8;
            put(&|_, _| v)
        }
        TM => put(&|r, c| (e[3 - r] as i32 + e[5 + c] as i32 - e[4] as i32).clamp(0, 255) as u8),
        VE => put(&|_, c| three(5 + c)),
        HE => put(&|r, _| {
            if r == 3 { ((e[1] + 3 * e[0] + 2) >> 2) as u8 } else { three(3 - r) }
        }),
        // Down to the left.
        4 => put(&|r, c| {
            if r + c == 6 { ((e[11] + 3 * e[12] + 2) >> 2) as u8 } else { three(6 + r + c) }
        }),
        // Down to the right.
        5 => put(&|r, c| three(4 + c - r)),
        // Steep to the right.
        6 => put(&|r, c| match (r, c) {
            (3, 0) => three(2),
            (2, 0) => three(3),
            (0 | 2, _) => two(4 + c - r / 2),
            _ => three(4 + c - r / 2),
        }),
        // Steep to the left.
        7 => put(&|r, c| match (r, c) {
            (2, 3) => three(10),
            (3, 3) => three(11),
            (0 | 2, _) => two(5 + c + r / 2),
            _ => three(6 + c + r / 2),
        }),
        // Flat, down.
        8 => put(&|r, c| {
            let k = 2 * r as i32 - c as i32;
            match k {
                _ if k >= 0 && k % 2 == 0 => two(3 - k as usize / 2),
                _ if k >= 0 => three(4 - (k as usize + 1) / 2),
                -1 => three(4),
                _ => three((3 - k) as usize),
            }
        }),
        // Flat, up.
        _ => put(&|r, c| {
            let k = 2 * r + c;
            match k {
                0 | 2 | 4 => two(2 - k / 2),
                1 | 3 => three(2 - k / 2),
                5 => ((e[1] + 3 * e[0] + 2) >> 2) as u8,
                _ => e[0] as u8,
            }
        }),
    }
}

/// Add what the numbers of a block stand for. Often only the first is there.
fn add(t: &mut [u8; W * 17], at: usize, d: &[i16; 16], there: u8) {
    let put = |o: &mut u8, v: i32| *o = (*o as i32 + (v + 4 >> 3)).clamp(0, 255) as u8;
    if there <= 1 {
        if d[0] != 0 {
            (0..4).for_each(|r| t[at + r * W..][..4].iter_mut().for_each(|o| put(o, d[0] as i32)));
        }
        return;
    }
    // A broken file may hold numbers that are far too large.
    let turn = |v: [i32; 4]| {
        let v = v.map(|v| v as i16 as i32);
        let (a, b) = (v[0] + v[2], v[0] - v[2]);
        let c = (v[1] * 35468 >> 16) - (v[3] + (v[3] * 20091 >> 16));
        let d = (v[1] + (v[1] * 20091 >> 16)) + (v[3] * 35468 >> 16);
        [a + d, b + c, b - c, a - d]
    };
    let cols: [[i32; 4]; 4] = std::array::from_fn(|c| turn(std::array::from_fn(|r| d[r * 4 + c] as i32)));
    for r in 0..4 {
        let v = turn(std::array::from_fn(|c| cols[c][r]));
        t[at + r * W..][..4].iter_mut().zip(v).for_each(|(o, v)| put(o, v));
    }
}

/// From where on a difference is taken for part of the picture.
#[derive(Clone, Copy)]
struct Limits {
    edge: i32,
    inside: i32,
    lively: i32,
}

fn small(v: i32) -> i32 {
    v.clamp(-128, 127)
}

#[inline(always)]
fn plain(p: &mut [u8], i: usize, step: usize, l: &Limits) {
    let v = |k: usize| p[i + k * step - 2 * step] as i32;
    let (p1, p0, q0, q1) = (v(0), v(1), v(2), v(3));
    if (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) > l.edge {
        return;
    }
    let a = small(small(p1 - q1) + 3 * (q0 - p0));
    p[i] = (q0 - (small(a + 4) >> 3)).clamp(0, 255) as u8;
    p[i - step] = (p0 + (small(a + 3) >> 3)).clamp(0, 255) as u8;
}

/// Smooth along an edge of `n` pixels that lie `along` apart. `step` leads
/// across it.
#[inline(always)]
fn edge<const LARGE: bool>(p: &mut [u8], from: usize, step: usize, along: usize, n: usize, l: &Limits) {
    for i in 0..n {
        let i = from + i * along;
        let s = &mut p[i - 4 * step..=i + 3 * step];
        let v: [i32; 8] = std::array::from_fn(|k| s[k * step] as i32);
        let [p3, p2, p1, p0, q0, q1, q2, q3] = v;
        let calm = |a: i32, b: i32| (a - b).abs() <= l.inside;
        if (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) > l.edge || !(calm(p3, p2) && calm(p2, p1) && calm(p1, p0) && calm(q3, q2) && calm(q2, q1) && calm(q1, q0)) {
            continue;
        }
        let lively = (p1 - p0).abs() > l.lively || (q1 - q0).abs() > l.lively;
        let mut put = |k: usize, v: i32| s[k * step] = v.clamp(0, 255) as u8;
        if LARGE && !lively {
            let w = small(small(p1 - q1) + 3 * (q0 - p0));
            for (k, m) in [27, 18, 9].into_iter().enumerate() {
                let a = m * w + 63 >> 7;
                put(3 - k, v[3 - k] + a);
                put(4 + k, v[4 + k] - a);
            }
            continue;
        }
        let a = small(if LARGE || lively { small(p1 - q1) } else { 0 } + 3 * (q0 - p0));
        let (f, e) = (small(a + 4) >> 3, small(a + 3) >> 3);
        put(4, q0 - f);
        put(3, p0 + e);
        if !lively {
            let a = f + 1 >> 1;
            put(5, q1 - a);
            put(2, p1 + a);
        }
    }
}
