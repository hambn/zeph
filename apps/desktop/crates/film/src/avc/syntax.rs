//! The parts of a block as they are written, in bits or packed.

use super::cabac::Cabac;
use super::head::Kind;
use super::macroblock::{Mb, Slice, Source, What, place};
use super::tables::*;

/// Codes by how many zeros come first and the three bits after the first one: length and meaning.
type Quick = [[(u8, u8); 8]; 16];

const fn quick<const N: usize>(codes: &[(u8, u8); N]) -> Quick {
    let mut out = [[(0, 0); 8]; 16];
    let mut i = 0;
    while i < N {
        let (len, bits) = codes[i];
        if len > 0 {
            let used = 8 - bits.leading_zeros();
            let mut zeros = len as u32 - used;
            // What follows the first one, and how many bits of it are free.
            let (rest, free) = if used == 0 { (0, 3) } else { ((bits as usize) & ((1 << (used - 1)) - 1), 4 - used) };
            loop {
                let mut k = 0;
                while k < 1 << free {
                    out[zeros as usize][rest << free | k] = (len, i as u8);
                    k += 1;
                }
                zeros += 1;
                // Zeros alone mean the same with more behind them.
                if used > 0 || zeros > 15 {
                    break;
                }
            }
        }
        i += 1;
    }
    out
}

const fn quicks<const N: usize, const M: usize>(all: &[[(u8, u8); N]; M]) -> [Quick; M] {
    let mut out = [[[(0, 0); 8]; 16]; M];
    let mut i = 0;
    while i < M {
        out[i] = quick(&all[i]);
        i += 1;
    }
    out
}

/// How many there are, times four, and how many of them are ones.
const fn flat(all: &[[(u8, u8); 4]; 17]) -> [(u8, u8); 68] {
    let mut out = [(0, 0); 68];
    let mut i = 0;
    while i < 68 {
        out[i] = all[i / 4][i % 4];
        i += 1;
    }
    out
}

static TOKENS: [Quick; 4] = quicks(&[flat(&TOKEN[0]), flat(&TOKEN[1]), flat(&TOKEN[2]), flat(&TOKEN[3])]);
static GAPS: [Quick; 15] = quicks(&ZEROS);
static GAPS_DC: [Quick; 3] = quicks(&ZEROS_DC);
static RUNS: [Quick; 7] = quicks(&RUN);

/// The coefficients of a block: which, and how large.
struct Found {
    n: usize,
    at: [u8; 64],
    v: [i32; 64],
}

fn look(b: &mut super::bits::Bits, q: &Quick) -> Option<u8> {
    let next = b.peek();
    let zeros = next.leading_zeros().min(15);
    let (len, v) = q[zeros as usize][(next << zeros << 1 >> 29) as usize];
    b.skip(len as u32);
    (len > 0).then_some(v)
}

/// Written in bits: how many, how large from the last to the first, and the zeros between them.
fn plain(b: &mut super::bits::Bits, near: usize, max: usize, f: &mut Found) -> Option<()> {
    let token = match near {
        0..=1 => look(b, &TOKENS[0])?,
        2..=3 => look(b, &TOKENS[1])?,
        4..=7 => look(b, &TOKENS[2])?,
        99 => look(b, &TOKENS[3])?,
        _ => match b.get(6) as u8 {
            3 => 0,
            v => v + 4,
        },
    };
    let (n, ones) = (token as usize >> 2, token as usize & 3);
    if n > max || ones > n {
        return None;
    }
    f.n = n;
    if n == 0 {
        return Some(());
    }
    for v in &mut f.v[..ones] {
        *v = if b.flag() { -1 } else { 1 };
    }
    let mut size = (n > 10 && ones < 3) as u32;
    for i in ones..n {
        let long = b.peek().leading_zeros();
        if long > 24 {
            return None;
        }
        b.skip(long + 1);
        let mut code = (long.min(15) as i32) << size;
        let more = match long {
            14 if size == 0 => 4,
            15.. => long - 3,
            _ => size,
        };
        code += b.get(more) as i32;
        if long >= 15 && size == 0 {
            code += 15;
        }
        if long >= 16 {
            code += (1 << (long - 3)) - 4096;
        }
        if i == ones && ones < 3 {
            code += 2;
        }
        let v = if code & 1 == 0 { (code + 2) >> 1 } else { (-code - 1) >> 1 };
        f.v[i] = v;
        if size == 0 {
            size = 1;
        }
        if v.abs() > 3 << (size - 1) && size < 6 {
            size += 1;
        }
    }
    let mut zeros = 0;
    if n < max {
        zeros = look(b, if max == 4 { &GAPS_DC[n - 1] } else { &GAPS[n - 1] })? as usize;
    }
    let mut at = n + zeros;
    if at > max {
        return None;
    }
    for i in 0..n {
        at -= 1;
        f.at[i] = at as u8;
        if zeros > 0 && i + 1 < n {
            let run = look(b, &RUNS[zeros.min(7) - 1])? as usize;
            zeros = zeros.checked_sub(run)?;
            at -= run;
        }
    }
    Some(())
}

/// What packed coefficients belong to, as the numbers of the states start.
#[derive(Clone, Copy)]
enum Sort {
    Averages,
    Rest,
    Whole,
    ColorAverages,
    Color,
}

/// Packed: which ones, then how large from the last to the first.
fn packed(c: &mut Cabac, sort: Sort, max: usize, f: &mut Found) {
    let k = sort as usize;
    let (some, last, size) = (105 + [0, 15, 29, 44, 47][k], 166 + [0, 15, 29, 44, 47][k], 227 + [0, 10, 20, 30, 39][k]);
    let few = matches!(sort, Sort::ColorAverages);
    let which = |i: usize| if few { i.min(2) } else { i };
    f.n = 0;
    let mut i = 0;
    loop {
        if i == max - 1 {
            f.at[f.n] = i as u8;
            f.n += 1;
            break;
        }
        if c.bit(some + which(i)) {
            f.at[f.n] = i as u8;
            f.n += 1;
            if c.bit(last + which(i)) {
                break;
            }
        }
        i += 1;
    }
    levels(c, size, 4 - few as usize, f);
}

fn packed8(c: &mut Cabac, f: &mut Found) {
    f.n = 0;
    for i in 0..63 {
        if c.bit(402 + SIG8[i] as usize) {
            f.at[f.n] = i as u8;
            f.n += 1;
            if c.bit(417 + LAST8[i] as usize) {
                return levels(c, 426, 4, f);
            }
        }
    }
    f.at[f.n] = 63;
    f.n += 1;
    levels(c, 426, 4, f);
}

fn levels(c: &mut Cabac, from: usize, most: usize, f: &mut Found) {
    f.at[..f.n].reverse();
    let (mut ones, mut more) = (0, 0);
    for v in &mut f.v[..f.n] {
        let mut n = 1;
        if c.bit(from + if more > 0 { 0 } else { (1 + ones).min(4) }) {
            let state = from + 5 + most.min(more);
            n = 2;
            while n < 15 && c.bit(state) {
                n += 1;
            }
            if n == 15 {
                n += tail(c, 0);
            }
            more += 1;
        } else {
            ones += 1;
        }
        *v = if c.even() { -n } else { n };
    }
}

/// Large numbers, whose length grows with them.
fn tail(c: &mut Cabac, mut k: u32) -> i32 {
    let mut n = 0;
    while k < 20 && c.even() {
        n += 1 << k;
        k += 1;
    }
    for i in (0..k).rev() {
        n += (c.even() as i32) << i;
    }
    n
}

#[inline]
fn scaled(v: i32, by: u16, sixth: i32, base: i32) -> i16 {
    let v = v.wrapping_mul(by as i32);
    (if sixth >= base { v << (sixth - base) } else { v.wrapping_add(1 << (base - 1 - sixth)) >> (base - sixth) }) as i16
}

impl Slice<'_> {
    pub fn skipped(&mut self) -> bool {
        let used = |n: Option<usize>| n.is_some_and(|n| !self.mbs[n].skip) as usize;
        let k = used(self.a) + used(self.b) + if self.h.kind == Kind::B { 24 } else { 11 };
        match &mut self.from {
            Source::Packed(c) => c.bit(k),
            _ => false,
        }
    }

    /// The number of the kind of block, as the standard counts them.
    pub fn sort(&mut self) -> Option<u32> {
        let kind = self.h.kind;
        let count = |f: &dyn Fn(&Mb) -> bool| [self.a, self.b].iter().flatten().filter(|&&n| f(&self.mbs[n])).count();
        let near = match kind {
            Kind::I => count(&|m| m.what != What::Small),
            Kind::B => count(&|m| m.direct != 31),
            Kind::P => 0,
        };
        let c = match &mut self.from {
            Source::Bits(b) => return Some(b.ue()),
            Source::Packed(c) => c,
        };
        Some(match kind {
            Kind::I => {
                if !c.bit(3 + near) {
                    return Some(0);
                }
                large(c, 5, 1)
            }
            Kind::P => {
                if !c.bit(14) {
                    return Some(if !c.bit(15) { 3 * c.bit(16) as u32 } else { 2 - c.bit(17) as u32 });
                }
                if c.bit(17) { 5 + large(c, 17, 0) } else { 5 }
            }
            Kind::B => {
                if !c.bit(27 + near) {
                    return Some(0);
                }
                if !c.bit(30) {
                    return Some(1 + c.bit(32) as u32);
                }
                let mut n = c.bit(31) as u32;
                for _ in 0..3 {
                    n = n << 1 | c.bit(32) as u32;
                }
                match n {
                    0..=7 => n + 3,
                    13 => {
                        if c.bit(32) {
                            23 + large(c, 32, 0)
                        } else {
                            23
                        }
                    }
                    14 => 11,
                    15 => 22,
                    _ => (n << 1 | c.bit(32) as u32) - 4,
                }
            }
        })
    }

    /// The kind of one of the four parts of a block.
    pub fn quarter(&mut self) -> Option<u32> {
        let both = self.h.kind == Kind::B;
        let c = match &mut self.from {
            Source::Bits(b) => return Some(b.ue()).filter(|&n| n < if both { 13 } else { 4 }),
            Source::Packed(c) => c,
        };
        if !both {
            return Some(if c.bit(21) {
                0
            } else if !c.bit(22) {
                1
            } else {
                3 - c.bit(23) as u32
            });
        }
        if !c.bit(36) {
            return Some(0);
        }
        if !c.bit(37) {
            return Some(1 + c.bit(39) as u32);
        }
        let mut n = 3;
        if c.bit(38) {
            if c.bit(39) {
                return Some(11 + c.bit(39) as u32);
            }
            n = 7;
        }
        n += 2 * c.bit(39) as u32;
        Some(n + c.bit(39) as u32)
    }

    /// Which picture of a list of `n`. `near` counts those beside it that aren't the first.
    pub fn read_ref(&mut self, n: usize, near: usize) -> Option<i8> {
        if n == 1 {
            return Some(0);
        }
        let v = match &mut self.from {
            Source::Bits(b) if n == 2 => !b.flag() as u32,
            Source::Bits(b) => b.ue(),
            Source::Packed(c) => {
                let (mut v, mut k) = (0, near);
                while v < 32 && c.bit(54 + k) {
                    k = 4 + (k >> 2);
                    v += 1;
                }
                v
            }
        };
        ((v as usize) < n).then_some(v as i8)
    }

    /// How far off a movement is, in one direction. `near` is how much those beside it were.
    pub fn read_off(&mut self, down: bool, near: u32) -> i32 {
        let c = match &mut self.from {
            Source::Bits(b) => return b.se(),
            Source::Packed(c) => c,
        };
        let from = if down { 47 } else { 40 };
        if !c.bit(from + (near > 2) as usize + (near > 32) as usize) {
            return 0;
        }
        let mut n = 1;
        while n < 9 && c.bit(from + 2 + (n as usize).min(4)) {
            n += 1;
        }
        if n == 9 {
            n += tail(c, 3);
        }
        if c.even() { -n } else { n }
    }

    /// None in it when the likely one is right.
    pub fn read_mode(&mut self) -> Option<Option<u8>> {
        Some(match &mut self.from {
            Source::Bits(b) => (!b.flag()).then(|| b.get(3) as u8),
            Source::Packed(c) => (!c.bit(68)).then(|| c.bit(69) as u8 | (c.bit(69) as u8) << 1 | (c.bit(69) as u8) << 2),
        })
    }

    pub fn read_color_mode(&mut self) -> Option<u8> {
        if self.s.mono {
            return Some(0);
        }
        let other = |n: Option<usize>| n.is_some_and(|n| self.mbs[n].color != 0) as usize;
        let near = other(self.a) + other(self.b);
        let v = match &mut self.from {
            Source::Bits(b) => b.ue(),
            Source::Packed(c) => {
                if !c.bit(64 + near) {
                    0
                } else if !c.bit(67) {
                    1
                } else {
                    2 + c.bit(67) as u32
                }
            }
        };
        (v < 4).then_some(v as u8)
    }

    pub fn read_cbp(&mut self, intra: bool) -> Option<u8> {
        let of = |n: Option<usize>| n.map(|n| self.mbs[n].cbp);
        let (a, b) = (of(self.a), of(self.b));
        let mono = self.s.mono;
        let c = match &mut self.from {
            Source::Bits(b) => {
                let n = b.ue() as usize;
                let v = if mono { CBP_GREY.get(n)? } else { CBP.get(n)? };
                return Some(if intra { v.0 } else { v.1 });
            }
            Source::Packed(c) => c,
        };
        let mut v = 0u8;
        for i in 0..4 {
            let left = if i & 1 == 1 { v >> (i - 1) & 1 == 0 } else { a.is_some_and(|a| a >> (i + 1) & 1 == 0) };
            let top = if i & 2 == 2 { v >> (i - 2) & 1 == 0 } else { b.is_some_and(|b| b >> (i + 2) & 1 == 0) };
            v |= (c.bit(73 + left as usize + 2 * top as usize) as u8) << i;
        }
        if !mono {
            let with = |f: &dyn Fn(u8) -> bool| a.is_some_and(|a| f(a >> 4)) as usize + 2 * b.is_some_and(|b| f(b >> 4)) as usize;
            if c.bit(77 + with(&|c| c != 0)) {
                v |= 16 << c.bit(81 + with(&|c| c == 2)) as u8;
            }
        }
        Some(v)
    }

    pub fn read_t8(&mut self) -> Option<bool> {
        let has = |n: Option<usize>| n.is_some_and(|n| self.mbs[n].t8) as usize;
        let k = 399 + has(self.a) + has(self.b);
        Some(match &mut self.from {
            Source::Bits(b) => b.flag(),
            Source::Packed(c) => c.bit(k),
        })
    }

    pub fn read_qp(&mut self) -> Option<()> {
        let d = match &mut self.from {
            Source::Bits(b) => b.se(),
            Source::Packed(c) => {
                let (mut n, mut k) = (0, self.turned as usize);
                while n < 105 && c.bit(60 + k) {
                    k = 2 + (k >> 1);
                    n += 1;
                }
                if n & 1 == 1 { (n + 1) >> 1 } else { -(n >> 1) }
            }
        };
        self.turned = d != 0;
        if !(-26..=25).contains(&d) {
            return None;
        }
        self.qp = (self.qp + d + 52) % 52;
        Some(())
    }

    /// How many coefficients the blocks at the left and above have. The colours have two in a row.
    fn beside(&self, from: usize, wide: usize, i: usize) -> (Option<u8>, Option<u8>) {
        let (x, last) = (i % wide, wide * (wide - 1));
        let left = if x > 0 { Some(self.mb.count[from + i - 1]) } else { self.a.map(|n| self.mbs[n].count[from + i + wide - 1]) };
        let top = if i >= wide { Some(self.mb.count[from + i - wide]) } else { self.b.map(|n| self.mbs[n].count[from + i + last]) };
        (left, top)
    }

    /// One block of up to 16, and whether there is anything in it.
    fn read_block(&mut self, sort: Sort, near: (Option<u8>, Option<u8>), max: usize, f: &mut Found) -> Option<()> {
        f.n = 0;
        match &mut self.from {
            Source::Bits(b) => {
                let near = match near {
                    _ if matches!(sort, Sort::ColorAverages) => 99,
                    (Some(a), Some(b)) => (a as usize + b as usize + 1) >> 1,
                    (Some(a), None) | (None, Some(a)) => a as usize,
                    _ => 0,
                };
                plain(b, near, max, f)
            }
            Source::Packed(c) => {
                let intra = self.mb.what != What::Inter;
                let some = |n: Option<u8>| n.map_or(intra, |n| n != 0) as usize;
                if c.bit(85 + sort as usize * 4 + some(near.0) + 2 * some(near.1)) {
                    packed(c, sort, max, f);
                }
                Some(())
            }
        }
    }

    /// Brightness. `large` when the averages come by themselves.
    pub fn read_luma(&mut self, large: bool) -> Option<()> {
        let mut f = Found { n: 0, at: [0; 64], v: [0; 64] };
        let (sixth, rest) = (self.qp / 6, self.qp as usize % 6);
        let intra = self.mb.what != What::Inter;
        let by = &self.scales.four[if intra { 0 } else { 3 }][rest];
        if large {
            let near = match &self.from {
                Source::Bits(_) => self.beside(0, 4, 0),
                _ => (self.a.map(|n| self.mbs[n].dc & 1), self.b.map(|n| self.mbs[n].dc & 1)),
            };
            self.read_block(Sort::Averages, near, 16, &mut f)?;
            if f.n > 0 {
                self.mb.dc |= 1;
                let mut c = [0; 16];
                for k in 0..f.n {
                    c[ZIGZAG4[f.at[k] as usize] as usize] = f.v[k];
                }
                let c = super::transform::averages(&c, by[0] as i32, sixth);
                for z in 0..16 {
                    let (bx, by) = place(z);
                    self.coef[z * 16] = c[by * 4 + bx];
                }
            }
        }
        for z in 0..16 {
            if self.mb.cbp >> (z / 4) & 1 == 0 {
                continue;
            }
            let (bx, y) = place(z);
            let i = y * 4 + bx;
            if self.mb.t8 {
                let by = &self.scales.eight[!intra as usize][rest];
                if let Source::Packed(c) = &mut self.from {
                    if z & 3 == 0 {
                        packed8(c, &mut f);
                        for k in 0..f.n {
                            let at = ZIGZAG8[f.at[k] as usize] as usize;
                            self.coef[z * 16 + at] = scaled(f.v[k], by[at], sixth, 6);
                        }
                        for k in [0, 1, 4, 5] {
                            self.mb.count[i + k] = f.n as u8;
                        }
                        self.mb.coded |= 0x33 << i;
                    }
                    continue;
                }
                self.read_block(Sort::Whole, self.beside(0, 4, i), 16, &mut f)?;
                for k in 0..f.n {
                    let at = ZIGZAG8[f.at[k] as usize * 4 + z % 4] as usize;
                    self.coef[z / 4 * 64 + at] = scaled(f.v[k], by[at], sixth, 6);
                }
                self.mb.count[i] = f.n as u8;
                if f.n > 0 {
                    let (bx, y) = place(z & !3);
                    self.mb.coded |= 0x33 << (y * 4 + bx);
                }
                continue;
            }
            let (sort, skip) = if large { (Sort::Rest, 1) } else { (Sort::Whole, 0) };
            self.read_block(sort, self.beside(0, 4, i), 16 - skip, &mut f)?;
            for k in 0..f.n {
                let at = ZIGZAG4[f.at[k] as usize + skip] as usize;
                self.coef[z * 16 + at] = scaled(f.v[k], by[at], sixth, 4);
            }
            self.mb.count[i] = f.n as u8;
            self.mb.coded |= ((f.n > 0) as u16) << i;
        }
        Some(())
    }

    pub fn read_color(&mut self) -> Option<()> {
        let much = self.mb.cbp >> 4;
        if much == 0 {
            return Some(());
        }
        let mut f = Found { n: 0, at: [0; 64], v: [0; 64] };
        let intra = self.mb.what != What::Inter;
        let qp = self.p.color.map(|o| super::macroblock::color_qp(self.qp + o) as usize);
        let list = |k: usize| k + if intra { 1 } else { 4 };
        for k in 0..2 {
            let of = |n: Option<usize>| n.map(|n| self.mbs[n].dc >> (k + 1) & 1);
            self.read_block(Sort::ColorAverages, (of(self.a), of(self.b)), 4, &mut f)?;
            if f.n > 0 {
                self.mb.dc |= 2 << k;
                let mut c = [0; 4];
                for i in 0..f.n {
                    c[f.at[i] as usize] = f.v[i];
                }
                let c = super::transform::averages2(&c, self.scales.four[list(k)][qp[k] % 6][0] as i32, qp[k] as i32 / 6);
                for (i, c) in c.into_iter().enumerate() {
                    self.coef[256 + k * 64 + i * 16] = c;
                }
            }
        }
        if much & 2 == 0 {
            return Some(());
        }
        for k in 0..2 {
            let by = &self.scales.four[list(k)][qp[k] % 6];
            for i in 0..4 {
                self.read_block(Sort::Color, self.beside(16 + k * 4, 2, i), 15, &mut f)?;
                for n in 0..f.n {
                    let at = ZIGZAG4[f.at[n] as usize + 1] as usize;
                    self.coef[256 + k * 64 + i * 16 + at] = scaled(f.v[n], by[at], qp[k] as i32 / 6, 4);
                }
                self.mb.count[16 + k * 4 + i] = f.n as u8;
            }
        }
        Some(())
    }
}

/// A block foretold as a whole, or bare pixels. `own` is 1 in slices that have nothing else.
fn large(c: &mut Cabac, from: usize, own: usize) -> u32 {
    if c.end() {
        return 25;
    }
    let mut n = 1 + 12 * c.bit(from + 1) as u32;
    if c.bit(from + 2) {
        n += 4 + 4 * c.bit(from + 2 + own) as u32;
    }
    n += 2 * c.bit(from + 3 + own) as u32;
    n + c.bit(from + 3 + 2 * own) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avc::bits::Bits;

    /// Every code of the standard is found again by the short tables.
    #[test]
    fn short_tables_know_every_code() {
        let check = |codes: &[(u8, u8)], q: &Quick| {
            for (i, &(len, bits)) in codes.iter().enumerate().filter(|(_, c)| c.0 > 0) {
                for rest in [0u64, !0, 0x5555_5555_5555_5555] {
                    let v = (bits as u64) << (64 - len as u32) | rest >> 1 >> (len - 1);
                    let v = v.to_be_bytes();
                    let mut b = Bits::new(&v);
                    // More zeros than any code has mean nothing.
                    assert_eq!(look(&mut b, q), Some(i as u8), "{len} {bits:b}");
                    assert_eq!(b.at(), len as usize);
                }
            }
        };
        (0..4).for_each(|i| check(&flat(&TOKEN[i]), &TOKENS[i]));
        (0..15).for_each(|i| check(&ZEROS[i], &GAPS[i]));
        (0..3).for_each(|i| check(&ZEROS_DC[i], &GAPS_DC[i]));
        (0..7).for_each(|i| check(&RUN[i], &RUNS[i]));
    }
}
