//! Reads the WebP pictures that lose nothing, and the see-through part of the
//! others. Rows come one after another, and only as much of what came before
//! is kept as can be asked for again.

use crate::source::Source;

struct Bits<'a, 's> {
    s: &'a mut Source<'s>,
    hold: u64,
    n: u32,
    /// How much was read past the end.
    past: u32,
}

impl Bits<'_, '_> {
    #[inline(always)]
    fn fill(&mut self) {
        if self.n > 32 {
            return;
        }
        match self.s.ahead(4).first_chunk::<4>() {
            Some(d) => {
                self.hold |= (u32::from_le_bytes(*d) as u64) << self.n;
                self.n += 32;
                self.s.pass(4);
            }
            None => {
                while self.n <= 32 {
                    match self.s.byte() {
                        Some(b) => self.hold |= (b as u64) << self.n,
                        None => self.past += 1,
                    }
                    self.n += 8;
                }
            }
        }
    }

    #[inline(always)]
    fn take(&mut self, n: u32) -> u32 {
        self.fill();
        let v = (self.hold & ((1u64 << n) - 1)) as u32;
        self.hold >>= n;
        self.n -= n;
        v
    }

    fn yes(&mut self) -> bool {
        self.take(1) == 1
    }
}

/// How many bits are looked up at once.
const QUICK: u32 = 8;
const LONGER: u16 = u16::MAX;

/// What stands for what. The numbers of all of them are in one list.
#[derive(Clone, Copy)]
struct Code {
    at: u32,
    bits: u8,
    /// The first code of each length above `QUICK`, how many there are, and
    /// where what they stand for begins.
    long: [(u16, u16, u16); 7],
}

/// The five codes that belong together: green, lengths and kept colours, then
/// red, blue, alpha and distances.
type Group = [Code; 5];

/// A picture inside, or the picture itself.
struct Flow {
    w: usize,
    all: Vec<u16>,
    groups: Vec<Group>,
    /// Which group each part of the picture uses.
    map: Vec<u16>,
    map_bits: u32,
    /// Colours used not long ago.
    kept: Vec<u32>,
    kept_bits: u32,
    /// What came before.
    back: Vec<u32>,
    at: usize,
    /// What is left to repeat, and from how far back.
    copy: usize,
    dist: usize,
}

/// The farthest that something can be repeated from.
const FAR: usize = 1 << 20;

/// Where the nearest places to repeat from are: rows up, and eight minus the
/// columns to the right.
static NEAR: [u8; 120] = [
    24, 7, 23, 25, 40, 6, 39, 41, 22, 26, 38, 42, 56, 5, 55, 57, 21, 27, 54, 58, 37, 43, 72, 4, 71, 73, 20, 28, 53, 59, 70, 74, 36, 44, 88, 69, 75, 52, 60, 3, 87, 89,
    19, 29, 86, 90, 35, 45, 68, 76, 85, 91, 51, 61, 104, 2, 103, 105, 18, 30, 102, 106, 34, 46, 84, 92, 67, 77, 101, 107, 50, 62, 120, 1, 119, 121, 83, 93, 17, 31, 100,
    108, 66, 78, 118, 122, 33, 47, 117, 123, 49, 63, 99, 109, 82, 94, 0, 116, 124, 65, 79, 16, 32, 98, 110, 48, 115, 125, 81, 95, 64, 114, 126, 97, 111, 80, 113, 127,
    96, 112,
];

impl Flow {
    fn new(b: &mut Bits, w: usize, h: usize, main: bool) -> Option<Flow> {
        let kept_bits = if b.yes() { b.take(4) } else { 0 };
        if kept_bits > 11 {
            return None;
        }
        let (mut map, mut map_bits) = (Vec::new(), 0);
        if main && b.yes() {
            map_bits = b.take(3) + 2;
            let (mw, mh) = (parts(w, map_bits), parts(h, map_bits));
            map = whole(b, mw, mh, |p| (p >> 8) as u16)?;
        }
        let count = map.iter().max().map_or(1, |m| *m as usize + 1);
        let mut f = Flow {
            w,
            all: Vec::new(),
            groups: Vec::new(),
            map,
            map_bits,
            kept: vec![0; if kept_bits > 0 { 1 << kept_bits } else { 0 }],
            kept_bits,
            back: vec![0; (w * h).next_power_of_two().min(FAR)],
            at: 0,
            copy: 0,
            dist: 0,
        };
        for _ in 0..count {
            let green = 256 + 24 + f.kept.len();
            let mut code = |n: usize| code(b, n, &mut f.all);
            f.groups.push([code(green)?, code(256)?, code(256)?, code(256)?, code(40)?]);
            if b.past > 8 {
                return None;
            }
        }
        Some(f)
    }

    #[inline(always)]
    fn read(&self, b: &mut Bits, c: &Code) -> usize {
        b.fill();
        let v = self.all[c.at as usize + (b.hold as usize & ((1 << c.bits) - 1))];
        if v != LONGER {
            b.hold >>= v >> 12;
            b.n -= (v >> 12) as u32;
            return (v & 0xfff) as usize;
        }
        let mut code = ((b.hold as u32 & 255).reverse_bits() >> 24) as u16;
        for (i, (first, count, at)) in c.long.iter().enumerate() {
            let bit = QUICK as usize + i;
            code = code << 1 | (b.hold >> bit & 1) as u16;
            if code.wrapping_sub(*first) < *count {
                b.hold >>= bit + 1;
                b.n -= bit as u32 + 1;
                return self.all[c.at as usize + (*at + (code - *first)) as usize] as usize;
            }
        }
        0
    }

    #[inline(always)]
    fn put(&mut self, o: &mut u32, p: u32) {
        *o = p;
        let n = self.back.len() - 1;
        self.back[self.at & n] = p;
        self.at += 1;
        if self.kept_bits > 0 {
            self.kept[(0x1e35a7bdu32.wrapping_mul(p) >> (32 - self.kept_bits)) as usize] = p;
        }
    }

    /// The next row, or `None` when nothing more comes.
    fn row(&mut self, b: &mut Bits, out: &mut [u32]) -> Option<()> {
        if b.past > 8 {
            return None;
        }
        let y = self.at / self.w;
        let map = if self.map.is_empty() { 0 } else { (y >> self.map_bits) * parts(self.w, self.map_bits) };
        let mut x = 0;
        let mut group = 0;
        let mut fresh = true;
        while x < self.w {
            if self.copy > 0 {
                let n = self.copy.min(self.w - x);
                let mask = self.back.len() - 1;
                for o in &mut out[x..x + n] {
                    let p = self.back[self.at.wrapping_sub(self.dist) & mask];
                    self.put(o, p);
                }
                self.copy -= n;
                x += n;
                fresh = true;
                continue;
            }
            if !self.map.is_empty() && (fresh || x & ((1 << self.map_bits) - 1) == 0) {
                group = self.map[map + (x >> self.map_bits)] as usize;
                fresh = false;
            }
            let g = self.read(b, &self.groups[group][0]);
            if g < 256 {
                let r = self.read(b, &self.groups[group][1]);
                let blue = self.read(b, &self.groups[group][2]);
                let a = self.read(b, &self.groups[group][3]);
                self.put(&mut out[x], (a << 24 | r << 16 | g << 8 | blue) as u32);
                x += 1;
            } else if g < 280 {
                self.copy = far(b, g - 256);
                let d = self.read(b, &self.groups[group][4]);
                let d = far(b, d);
                self.dist = match NEAR.get(d - 1) {
                    Some(n) => ((n >> 4) as usize * self.w + 8).saturating_sub(*n as usize & 15).max(1),
                    None => d - 120,
                };
                if self.dist > self.at {
                    return None;
                }
            } else {
                let p = *self.kept.get(g - 280)?;
                self.put(&mut out[x], p);
                x += 1;
            }
        }
        Some(())
    }
}

/// A length or a distance.
fn far(b: &mut Bits, code: usize) -> usize {
    if code < 4 {
        return code + 1;
    }
    let more = (code - 2) >> 1;
    ((2 + (code & 1)) << more) + b.take(more as u32) as usize + 1
}

fn parts(n: usize, bits: u32) -> usize {
    n.div_ceil(1 << bits)
}

/// One of the small pictures that say how the large one is packed.
fn whole<T>(b: &mut Bits, w: usize, h: usize, of: impl Fn(u32) -> T) -> Option<Vec<T>> {
    let mut f = Flow::new(b, w, h, false)?;
    let mut row = vec![0; w];
    let mut all = Vec::with_capacity(w * h);
    for _ in 0..h {
        f.row(b, &mut row)?;
        all.extend(row.iter().map(|p| of(*p)));
    }
    Some(all)
}

/// Read what stands for each of `n` numbers.
fn code(b: &mut Bits, n: usize, all: &mut Vec<u16>) -> Option<Code> {
    let mut lens = [0u8; 256 + 24 + 2048];
    let lens = &mut lens[..n];
    if b.yes() {
        let two = b.yes();
        let first = if b.yes() { b.take(8) } else { b.take(1) };
        *lens.get_mut(first as usize)? = 1;
        if two {
            *lens.get_mut(b.take(8) as usize)? = 1;
        }
        return build(lens, all);
    }
    let mut sizes = [0u8; 19];
    let count = 4 + b.take(4) as usize;
    for i in [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].into_iter().take(count) {
        sizes[i] = b.take(3) as u8;
    }
    let start = all.len();
    let packed = build(&sizes, all)?;
    let mut left = n;
    if b.yes() {
        let bits = 2 + 2 * b.take(3);
        left = 2 + b.take(bits) as usize;
        if left > n {
            return None;
        }
    }
    let (mut i, mut last) = (0, 8);
    while i < n && left > 0 {
        left -= 1;
        b.fill();
        // None of these is longer than seven bits.
        let v = all[packed.at as usize + (b.hold as usize & ((1 << packed.bits) - 1))];
        b.take((v >> 12) as u32);
        let (len, times) = match v & 0xfff {
            16 => (last, 3 + b.take(2) as usize),
            17 => (0, 3 + b.take(3) as usize),
            18 => (0, 11 + b.take(7) as usize),
            v => (v as u8, 1),
        };
        if len > 0 {
            last = len;
        }
        lens.get_mut(i..i + times)?.fill(len);
        i += times;
    }
    all.truncate(start);
    build(lens, all)
}

fn build(lens: &[u8], all: &mut Vec<u16>) -> Option<Code> {
    let mut count = [0u16; 17];
    lens.iter().for_each(|l| count[*l as usize] += 1);
    let longest = (1..16).rev().find(|l| count[*l] > 0).unwrap_or(0);
    count[0] = 0;
    let at = all.len() as u32;
    let used: u16 = count.iter().sum();
    if used <= 1 {
        all.push(lens.iter().position(|l| *l > 0).unwrap_or(0) as u16);
        return Some(Code { at, bits: 0, long: [(0, 0, 0); 7] });
    }
    // Every row of bits has to stand for something.
    if (1..16).map(|l| (count[l] as u32) << (15 - l)).sum::<u32>() != 1 << 15 {
        return None;
    }
    let bits = (longest as u32).min(QUICK);
    let table = 1usize << bits;
    all.resize(all.len() + table, LONGER);
    let (mut next, mut code, mut place) = ([0u16; 17], 0, table as u16);
    let mut long = [(0, 0, 0); 7];
    let mut places = [0u16; 17];
    for l in 1..16 {
        next[l] = code;
        if l > QUICK as usize {
            long[l - QUICK as usize - 1] = (code, count[l], place);
            places[l] = place;
            place += count[l];
        }
        code = (code + count[l]) << 1;
    }
    all.resize(at as usize + place as usize, 0);
    let mine = &mut all[at as usize..];
    for (v, l) in lens.iter().enumerate().filter(|(_, l)| **l > 0) {
        let l = *l as usize;
        let c = next[l];
        next[l] += 1;
        if l > bits as usize {
            mine[places[l] as usize] = v as u16;
            places[l] += 1;
            continue;
        }
        let from = (c.reverse_bits() >> (16 - l)) as usize;
        for i in (from..table).step_by(1 << l) {
            mine[i] = v as u16 | (l as u16) << 12;
        }
    }
    Some(Code { at, bits: bits as u8, long })
}

/// What was done to the picture before it was packed.
enum Change {
    /// Only how much each pixel differs from a guess was kept.
    Guess {
        bits: u32,
        w: usize,
        ways: Vec<u8>,
        up: Vec<u32>,
    },
    /// Red and blue were made less by what the others are.
    Mix {
        bits: u32,
        w: usize,
        by: Vec<u32>,
    },
    Green,
    /// Only which colour it is was kept, several in one pixel if few.
    Table {
        bits: u32,
        w: usize,
        colours: Vec<u32>,
    },
}

/// Hands on the rows of a picture.
pub struct Rows<'a, 's> {
    bits: Bits<'a, 's>,
    changes: Vec<Change>,
    flow: Flow,
    y: usize,
}

/// The size, from its first five bytes.
pub fn measure(d: &[u8]) -> Option<(usize, usize)> {
    let n = u32::from_le_bytes(d.get(1..5)?.try_into().ok()?);
    (d[0] == 0x2f && n >> 29 == 0).then_some(((n & 0x3fff) as usize + 1, (n >> 14 & 0x3fff) as usize + 1))
}

impl<'a, 's> Rows<'a, 's> {
    /// From behind the size on.
    pub fn new(s: &'a mut Source<'s>, w: usize, h: usize) -> Option<Rows<'a, 's>> {
        let mut b = Bits { s, hold: 0, n: 0, past: 0 };
        let (mut changes, mut w) = (Vec::new(), w);
        while b.yes() {
            if changes.len() == 4 {
                return None;
            }
            changes.push(match b.take(2) {
                0 => {
                    let bits = b.take(3) + 2;
                    let ways = whole(&mut b, parts(w, bits), parts(h, bits), |p| (p >> 8) as u8 & 15)?;
                    Change::Guess { bits, w, ways, up: vec![0; w + 1] }
                }
                1 => {
                    let bits = b.take(3) + 2;
                    Change::Mix { bits, w, by: whole(&mut b, parts(w, bits), parts(h, bits), |p| p)? }
                }
                2 => Change::Green,
                _ => {
                    let n = b.take(8) as usize + 1;
                    let mut colours = whole(&mut b, n, 1, |p| p)?;
                    for i in 1..n {
                        colours[i] = plus(colours[i], colours[i - 1]);
                    }
                    let bits = [(2, 3), (4, 2), (16, 1)].iter().find(|(m, _)| n <= *m).map_or(0, |(_, b)| *b);
                    let was = w;
                    w = parts(w, bits);
                    Change::Table { bits, w: was, colours }
                }
            });
        }
        let flow = Flow::new(&mut b, w, h, true)?;
        Some(Rows { bits: b, changes, flow, y: 0 })
    }

    /// The next row, not multiplied by how much can be seen through it. `out`
    /// has room for a whole row.
    pub fn next(&mut self, out: &mut [u32]) -> Option<()> {
        self.flow.row(&mut self.bits, &mut out[..self.flow.w])?;
        let y = self.y;
        self.y += 1;
        for c in self.changes.iter_mut().rev() {
            match c {
                Change::Green => out.iter_mut().for_each(|p| {
                    let g = *p >> 8 & 255;
                    *p = (*p & 0xff00ff00) | ((*p & 0xff00ff) + (g << 16 | g)) & 0xff00ff;
                }),
                Change::Mix { bits, w, by } => {
                    let by = &by[(y >> *bits) * parts(*w, *bits)..];
                    for (row, by) in out[..*w].chunks_mut(1 << *bits).zip(by) {
                        let by = [*by as i8 as i32, (*by >> 8) as i8 as i32, (*by >> 16) as i8 as i32];
                        for p in row {
                            let green = (*p >> 8) as i8 as i32;
                            let red = (*p >> 16) as i32 + (by[0] * green >> 5) & 255;
                            let blue = *p as i32 + (by[1] * green >> 5) + (by[2] * red as i8 as i32 >> 5) & 255;
                            *p = (*p & 0xff00ff00) | (red << 16 | blue) as u32;
                        }
                    }
                }
                Change::Guess { bits, w, ways, up } => {
                    let w = *w;
                    let out = &mut out[..w];
                    if y == 0 {
                        let mut l = 0xff000000;
                        for p in out.iter_mut() {
                            l = plus(*p, l);
                            *p = l;
                        }
                    } else {
                        out[0] = plus(out[0], up[0]);
                        // Right of the last one above is the first one here.
                        up[w] = out[0];
                        let ways = &ways[(y >> *bits) * parts(w, *bits)..];
                        for (k, way) in ways[..parts(w, *bits)].iter().enumerate() {
                            let (a, b) = ((k << *bits).max(1), ((k + 1) << *bits).min(w));
                            if a < b {
                                unguess(*way, &mut out[a - 1..b], &up[a - 1..b + 1]);
                            }
                        }
                    }
                    up[..w].copy_from_slice(out);
                }
                Change::Table { bits, w, colours } => {
                    let each = 8 >> *bits;
                    for x in (0..*w).rev() {
                        let v = out[x >> *bits] >> 8 & 255;
                        let i = v >> ((x & ((1 << *bits) - 1)) * each) & ((1 << each) - 1);
                        out[x] = colours.get(i as usize).copied().unwrap_or(0);
                    }
                }
            }
        }
        Some(())
    }
}

/// All four parts added, each by itself.
#[inline(always)]
fn plus(a: u32, b: u32) -> u32 {
    ((a & 0xff00ff00).wrapping_add(b & 0xff00ff00) & 0xff00ff00) | ((a & 0xff00ff) + (b & 0xff00ff) & 0xff00ff)
}

#[inline(always)]
fn half(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xfefefefe) >> 1) + (a & b)
}

#[inline(always)]
fn each(f: impl Fn(i32) -> i32) -> u32 {
    (0..4).fold(0, |p, i| p | (f(i * 8).clamp(0, 255) as u32) << (i * 8))
}

/// `out` begins with the pixel on the left, `up` with the one above that.
fn unguess(way: u8, out: &mut [u32], up: &[u32]) {
    #[inline(always)]
    fn run(out: &mut [u32], up: &[u32], f: impl Fn(u32, u32, u32, u32) -> u32) {
        let mut l = out[0];
        for (p, u) in out[1..].iter_mut().zip(up.windows(3)) {
            l = plus(*p, f(l, u[1], u[0], u[2]));
            *p = l;
        }
    }
    let c = |p: u32, s: i32| (p >> s & 255) as i32;
    match way {
        1 => run(out, up, |l, _, _, _| l),
        2 => run(out, up, |_, t, _, _| t),
        3 => run(out, up, |_, _, _, tr| tr),
        4 => run(out, up, |_, _, tl, _| tl),
        5 => run(out, up, |l, t, _, tr| half(half(l, tr), t)),
        6 => run(out, up, |l, _, tl, _| half(l, tl)),
        7 => run(out, up, |l, t, _, _| half(l, t)),
        8 => run(out, up, |_, t, tl, _| half(tl, t)),
        9 => run(out, up, |_, t, _, tr| half(t, tr)),
        10 => run(out, up, |l, t, tl, tr| half(half(l, tl), half(t, tr))),
        11 => run(out, up, |l, t, tl, _| {
            let far = |a: u32| (0..4).map(|i| (c(a, i * 8) - c(tl, i * 8)).abs()).sum::<i32>();
            if far(t) < far(l) { l } else { t }
        }),
        12 => run(out, up, |l, t, tl, _| each(|s| c(l, s) + c(t, s) - c(tl, s))),
        13 => run(out, up, |l, t, tl, _| {
            let m = half(l, t);
            each(|s| c(m, s) + (c(m, s) - c(tl, s)) / 2)
        }),
        _ => run(out, up, |_, _, _, _| 0xff000000),
    }
}
