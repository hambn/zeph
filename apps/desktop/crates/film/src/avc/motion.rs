//! Where blocks are taken from: guessed from those around them, corrected, and taken.

use super::head::Kind;
use super::inter::{Made, Mix, lay, take};
use super::macroblock::{Mixing, Ref, Slice, Source};
use super::pic::Pic;

/// No block there, or none read yet.
const GONE: i8 = -2;
/// A block that isn't from this list.
const NONE: i8 = -1;

/// The 16 blocks of 4 x 4 with those around them, eight in a row: the first is at 12.
pub struct Moves {
    refs: [[i8; 40]; 2],
    mv: [[[i16; 2]; 40]; 2],
    off: [[[u8; 2]; 40]; 2],
    /// What nothing is said about: four pictures and 16 movements for each list.
    direct: ([[i8; 4]; 2], [[[i16; 2]; 16]; 2]),
    made: [Made; 2],
}

const fn cell(x: usize, y: usize) -> usize {
    12 + x + y * 8
}

impl Moves {
    pub const NEW: Moves =
        Moves { refs: [[GONE; 40]; 2], mv: [[[0; 2]; 40]; 2], off: [[[0; 2]; 40]; 2], direct: ([[NONE; 4]; 2], [[[0; 2]; 16]; 2]), made: [Made::NEW, Made::NEW] };

    pub fn set(&mut self, l: usize, (x, y): (usize, usize), (w, h): (usize, usize), r: i8, mv: [i16; 2]) {
        for y in y..y + h {
            let c = cell(x, y);
            self.refs[l][c..c + w].fill(r);
            self.mv[l][c..c + w].fill(mv);
        }
    }

    /// A block that is not from other pictures.
    pub fn none(&self, pic: &mut Pic, at: usize) {
        let (x, y, w) = (at % pic.w, at / pic.w, pic.w);
        for l in 0..2 {
            for j in 0..4 {
                pic.mv[l][(y * 4 + j) * w * 4 + x * 4..][..4].fill([0; 2]);
            }
            for j in 0..2 {
                let k = (y * 2 + j) * w * 2 + x * 2;
                pic.from[l][k..k + 2].fill(NONE);
                pic.who[l][k..k + 2].fill(0);
            }
        }
    }

    /// The likely movement of a block `w` wide: the middle one of three around it.
    fn guess(&self, l: usize, c: usize, w: usize, r: i8) -> [i16; 2] {
        let (refs, mv) = (&self.refs[l], &self.mv[l]);
        let right = if refs[c - 8 + w] == GONE { c - 9 } else { c - 8 + w };
        let near = [c - 1, c - 8, right];
        let mut same = near.iter().filter(|&&n| refs[n] == r);
        match (same.next(), same.next()) {
            (Some(&n), None) => return mv[n],
            (None, _) if refs[near[1]] == GONE && refs[near[2]] == GONE && refs[near[0]] != GONE => return mv[near[0]],
            _ => {}
        }
        let [a, b, c] = near.map(|n| mv[n]);
        let middle = |a: i16, b: i16, c: i16| a.max(b).min(a.min(b).max(c));
        [middle(a[0], b[0], c[0]), middle(a[1], b[1], c[1])]
    }
}

/// What a slice needs to foretell movement by time: how much of it belongs to each picture.
#[derive(Default)]
pub struct Direct {
    pub parts: Vec<Option<i32>>,
}

/// How far between two pictures this one is, of 256. None when that says nothing.
pub fn between(now: i32, first: &Ref, second: &Ref) -> Option<i32> {
    let td = second.pic.poc.wrapping_sub(first.pic.poc).clamp(-128, 127);
    if td == 0 || first.long {
        return None;
    }
    let tb = now.wrapping_sub(first.pic.poc).clamp(-128, 127);
    let tx = (16384 + (td / 2).abs()) / td;
    Some(((tb * tx + 32) >> 6).clamp(-1024, 1023))
}

/// The lists each half of a block is from, for kinds 4 to 21 of a slice from two.
const HALVES: [[u8; 2]; 9] = [[1, 1], [2, 2], [1, 2], [2, 1], [1, 3], [2, 3], [3, 1], [3, 2], [3, 3]];

/// The lists and the size of the pieces of a quarter, for slices from two.
const QUARTERS: [(u8, usize, usize); 13] =
    [(0, 2, 2), (1, 2, 2), (2, 2, 2), (3, 2, 2), (1, 2, 1), (1, 1, 2), (2, 2, 1), (2, 1, 2), (3, 2, 1), (3, 1, 2), (1, 1, 1), (2, 1, 1), (3, 1, 1)];

impl Slice<'_> {
    fn count(&self) -> usize {
        if self.h.kind == Kind::B { 2 } else { 1 }
    }

    /// What is around the block.
    pub fn load(&mut self) {
        let m = &mut *self.moves;
        let w = self.pic.w;
        let (x4, y4) = (self.x * 4, self.y * 4);
        for l in 0..2 {
            if l >= if self.h.kind == Kind::B { 2 } else { 1 } {
                (0..4).for_each(|y| {
                    m.refs[l][cell(0, y)..cell(4, y)].fill(NONE);
                    m.mv[l][cell(0, y)..cell(4, y)].fill([0; 2]);
                });
                continue;
            }
            m.refs[l] = [GONE; 40];
            m.mv[l] = [[0; 2]; 40];
            m.off[l] = [[0; 2]; 40];
            let get = |x: usize, y: usize| (self.pic.from[l][y / 2 * w * 2 + x / 2], self.pic.mv[l][y * w * 4 + x]);
            if let Some(a) = self.a {
                for j in 0..4 {
                    let c = cell(0, j) - 1;
                    (m.refs[l][c], m.mv[l][c]) = get(x4 - 1, y4 + j);
                    m.off[l][c] = self.mbs[a].off[l][j * 4 + 3];
                }
            }
            if let Some(b) = self.b {
                for i in 0..4 {
                    let c = cell(i, 0) - 8;
                    (m.refs[l][c], m.mv[l][c]) = get(x4 + i, y4 - 1);
                    m.off[l][c] = self.mbs[b].off[l][12 + i];
                }
            }
            if self.c.is_some() {
                (m.refs[l][8], m.mv[l][8]) = get(x4 + 4, y4 - 1);
            }
            if self.d.is_some() {
                (m.refs[l][3], m.mv[l][3]) = get(x4 - 1, y4 - 1);
            }
        }
    }

    pub fn guess_skip(&self) -> [i16; 2] {
        let m = &self.moves;
        let still = |c: usize| m.refs[0][c] == GONE || m.refs[0][c] == 0 && m.mv[0][c] == [0; 2];
        if still(cell(0, 0) - 1) || still(cell(0, 0) - 8) { [0; 2] } else { m.guess(0, cell(0, 0), 4, 0) }
    }

    /// How many of the 8 x 8 at the left and above a part are not from the first picture, the second two times.
    fn refs_near(&self, l: usize, i: usize, own: &[i8; 4]) -> usize {
        let w = self.pic.w;
        let k = (self.y * 2 + i / 2) * w * 2 + self.x * 2 + i % 2;
        let other = |n: Option<usize>, at: usize, part: usize| n.is_some_and(|n| self.pic.from[l][at] > 0 && self.mbs[n].direct >> part & 1 == 0);
        let left = if i & 1 == 1 { own[i - 1] > 0 } else { other(self.a, k.wrapping_sub(1), i + 1) };
        let top = if i & 2 == 2 { own[i - 2] > 0 } else { other(self.b, k.wrapping_sub(w * 2), i + 2) };
        left as usize + 2 * top as usize
    }

    /// Reads how a piece moved, on top of what is likely.
    fn piece(&mut self, l: usize, (x, y): (usize, usize), (w, h): (usize, usize), r: i8, likely: Option<[i16; 2]>) {
        let c = cell(x, y);
        let guess = likely.unwrap_or_else(|| self.moves.guess(l, c, w, r));
        let off = &self.moves.off[l];
        let near = [0, 1].map(|k| off[c - 1][k] as u32 + off[c - 8][k] as u32);
        let d = [self.read_off(false, near[0]), self.read_off(true, near[1])];
        self.moves.set(l, (x, y), (w, h), r, [0, 1].map(|k| (guess[k] as i32).wrapping_add(d[k]) as i16));
        if let Source::Packed(_) = self.from {
            let d = d.map(|d| d.unsigned_abs().min(255) as u8);
            (y..y + h).for_each(|y| self.moves.off[l][cell(x, y)..cell(x + w, y)].fill(d));
        }
    }

    /// Says whether every piece is large enough for the large transform.
    pub fn read_moves(&mut self, sort: u32) -> Option<bool> {
        let both = self.h.kind == Kind::B;
        let (uses, shape) = match (both, sort) {
            (true, 0) => {
                self.mb.direct = 31;
                self.find_direct()?;
                (0..4).for_each(|i| self.put_direct(i));
                return Some(self.s.corners);
            }
            (true, 1..=3) => ([sort as u8; 2], 0),
            (true, 4..=21) => (HALVES[(sort as usize - 4) / 2], 1 + (sort as usize & 1)),
            (false, 0..=2) => ([1; 2], sort as usize),
            (true, 22) | (false, 3 | 4) => return self.read_quarters(sort == 4),
            _ => return None,
        };
        let (w, h) = [(4, 4), (4, 2), (2, 4)][shape];
        let parts = if shape == 0 { 1 } else { 2 };
        // The second one is below or at the right.
        let second = if shape == 1 { 2 } else { 1 };
        let mut refs = [[NONE; 4]; 2];
        for l in 0..self.count() {
            for i in 0..parts {
                if uses[i] >> l & 1 == 1 {
                    let near = self.refs_near(l, i * second, &refs[l]);
                    let r = self.read_ref(self.h.active[l], near)?;
                    match shape {
                        0 => refs[l] = [r; 4],
                        1 => refs[l][i * 2..i * 2 + 2].fill(r),
                        _ => (refs[l][i], refs[l][i + 2]) = (r, r),
                    }
                }
            }
        }
        for l in 0..self.count() {
            for i in 0..parts {
                let r = refs[l][i * second];
                let at = if shape == 1 { (0, i * 2) } else { (i * 2, 0) };
                if r < 0 {
                    self.moves.set(l, at, (w, h), NONE, [0; 2]);
                    continue;
                }
                // Halves look to one side first.
                let c = cell(at.0, at.1);
                let m = &self.moves;
                let side = match (shape, i) {
                    (0, _) => None,
                    (1, 0) => Some(c - 8),
                    (1, _) | (_, 0) => Some(c - 1),
                    _ => Some(if m.refs[l][c - 6] == GONE { c - 9 } else { c - 6 }),
                };
                let likely = side.filter(|&n| m.refs[l][n] == r).map(|n| m.mv[l][n]);
                self.piece(l, at, (w, h), r, likely);
            }
        }
        Some(true)
    }

    fn read_quarters(&mut self, first: bool) -> Option<bool> {
        let both = self.h.kind == Kind::B;
        let mut sorts = [(0, 2, 2); 4];
        let mut fine = true;
        for (i, s) in sorts.iter_mut().enumerate() {
            let n = self.quarter()? as usize;
            *s = if both { QUARTERS[n] } else { [(1, 2, 2), (1, 2, 1), (1, 1, 2), (1, 1, 1)][n] };
            if s.0 == 0 {
                self.mb.direct |= 1 << i;
                fine &= self.s.corners;
            }
            fine &= (s.1, s.2) == (2, 2);
        }
        if self.mb.direct != 0 {
            self.find_direct()?;
        }
        let mut refs = [[NONE; 4]; 2];
        for l in 0..self.count() {
            for i in 0..4 {
                if sorts[i].0 >> l & 1 == 1 {
                    let near = self.refs_near(l, i, &refs[l]);
                    refs[l][i] = if first && !both { 0 } else { self.read_ref(self.h.active[l], near)? };
                }
            }
        }
        for l in 0..self.count() {
            for (i, &(uses, w, h)) in sorts.iter().enumerate() {
                let (x, y) = (i % 2 * 2, i / 2 * 2);
                if uses == 0 {
                    self.put(l, i);
                } else if uses >> l & 1 == 0 {
                    self.moves.set(l, (x, y), (2, 2), NONE, [0; 2]);
                } else {
                    for y in (y..y + 2).step_by(h) {
                        for x in (x..x + 2).step_by(w) {
                            self.piece(l, (x, y), (w, h), refs[l][i], None);
                        }
                    }
                }
            }
        }
        Some(fine)
    }

    fn put(&mut self, l: usize, i: usize) {
        let m = &mut *self.moves;
        for k in 0..4 {
            let (x, y) = (i % 2 * 2 + k % 2, i / 2 * 2 + k / 2);
            m.refs[l][cell(x, y)] = m.direct.0[l][i];
            m.mv[l][cell(x, y)] = m.direct.1[l][y * 4 + x];
        }
    }

    pub fn put_direct(&mut self, i: usize) {
        self.put(0, i);
        self.put(1, i);
    }

    /// What isn't said: from what is around, or from the picture after this one.
    pub fn find_direct(&mut self) -> Option<()> {
        let lists = self.lists;
        let next = lists[1].first()?;
        let w = self.pic.w;
        let place = |i: usize| if self.s.corners { (i % 4 / 2 * 3, i / 8 * 3) } else { (i % 4, i / 4) };
        let there = |i: usize| {
            let (x, y) = place(i);
            let (x, y) = (self.x * 4 + x, self.y * 4 + y);
            let (k, n) = (y / 2 * w * 2 + x / 2, y * w * 4 + x);
            let l = (next.pic.from[0][k] < 0) as usize;
            (next.pic.from[l][k], next.pic.who[l][k], next.pic.mv[l][n])
        };
        if !self.h.spatial {
            let mut refs = [[0; 4]; 2];
            let mut mvs = [[[0; 2]; 16]; 2];
            for i in 0..16 {
                let (r, who, mv) = there(i);
                let r = if r < 0 { 0 } else { lists[0].iter().position(|r| r.pic.id == who).unwrap_or(0) };
                refs[0][i / 8 * 2 + i % 4 / 2] = r as i8;
                match *self.direct.parts.get(r)? {
                    Some(part) => {
                        mvs[0][i] = mv.map(|v| ((part * v as i32 + 128) >> 8) as i16);
                        mvs[1][i] = [0, 1].map(|k| mvs[0][i][k].wrapping_sub(mv[k]));
                    }
                    None => mvs[0][i] = mv,
                }
            }
            self.moves.direct = (refs, mvs);
            return Some(());
        }
        let c = cell(0, 0);
        let m = &self.moves;
        let mut refs = [NONE; 2];
        for (l, r) in refs.iter_mut().enumerate() {
            let right = if m.refs[l][8] == GONE { 3 } else { 8 };
            // As numbers without a sign, those that aren't there are the largest.
            *r = [c - 1, c - 8, right].map(|n| m.refs[l][n].max(NONE) as u8).into_iter().min()? as i8;
        }
        if refs == [NONE; 2] {
            self.moves.direct = ([[0; 4]; 2], [[[0; 2]; 16]; 2]);
            return Some(());
        }
        let likely = [0, 1].map(|l| if refs[l] < 0 { [0; 2] } else { m.guess(l, c, 4, refs[l]) });
        let mut mvs = [[likely[0]; 16], [likely[1]; 16]];
        // What rests in the next picture rests here.
        if !next.long && (0..2).any(|l| refs[l] == 0 && likely[l] != [0; 2]) {
            for i in 0..16 {
                let (r, _, mv) = there(i);
                if r == 0 && mv.iter().all(|v| (-1..=1).contains(v)) {
                    (0..2).filter(|&l| refs[l] == 0).for_each(|l| mvs[l][i] = [0; 2]);
                }
            }
        }
        self.moves.direct = (refs.map(|r| [r; 4]), mvs);
        Some(())
    }

    /// Remembers it for the blocks and pictures after this one.
    pub fn store(&mut self) -> Option<()> {
        let w = self.pic.w;
        for l in 0..2 {
            let m = &self.moves;
            for j in 0..4 {
                let c = cell(0, j);
                self.pic.mv[l][(self.y * 4 + j) * w * 4 + self.x * 4..][..4].copy_from_slice(&m.mv[l][c..c + 4]);
                self.mb.off[l][j * 4..j * 4 + 4].copy_from_slice(&m.off[l][c..c + 4]);
            }
            for i in 0..4 {
                let r = m.refs[l][cell(i % 2 * 2, i / 2 * 2)];
                let k = (self.y * 2 + i / 2) * w * 2 + self.x * 2 + i % 2;
                self.pic.from[l][k] = r;
                self.pic.who[l][k] = if r < 0 { 0 } else { self.lists[l].get(r as usize)?.pic.id };
            }
        }
        Some(())
    }

    /// Takes the pixels, in pieces as large as can be.
    pub fn foretell(&mut self) -> Option<()> {
        let m = &self.moves;
        let same = |c: usize, d: usize| (0..2).all(|l| m.refs[l][c] == m.refs[l][d] && m.mv[l][c] == m.mv[l][d]);
        let quarter = [0, 2, 16, 18].map(|q| cell(0, 0) + q);
        if quarter.iter().all(|&c| same(c, c + 1) && same(c, c + 8) && same(c, c + 9)) {
            let [a, b, c, d] = quarter;
            let (wide, high) = (same(a, b) && same(c, d), same(a, c) && same(b, d));
            let (w, h) = (if wide { 4 } else { 2 }, if high { 4 } else { 2 });
            for y in (0..4).step_by(h) {
                for x in (0..4).step_by(w) {
                    self.fetch((x, y), (w, h))?;
                }
            }
            return Some(());
        }
        for i in 0..4 {
            let (x, y) = (i % 2 * 2, i / 2 * 2);
            let c = quarter[i];
            let m = &self.moves;
            let same = |c: usize, d: usize| (0..2).all(|l| m.mv[l][c] == m.mv[l][d]);
            let (wide, high) = (same(c, c + 1) && same(c + 8, c + 9), same(c, c + 8) && same(c + 1, c + 9));
            let (w, h) = (if wide { 2 } else { 1 }, if high { 2 } else { 1 });
            for y in (y..y + 2).step_by(h) {
                for x in (x..x + 2).step_by(w) {
                    self.fetch((x, y), (w, h))?;
                }
            }
        }
        Some(())
    }

    fn fetch(&mut self, (x, y): (usize, usize), (w, h): (usize, usize)) -> Option<()> {
        let c = cell(x, y);
        let (px, py) = (self.x * 16 + x * 4, self.y * 16 + y * 4);
        let size = (w * 4, h * 4);
        let mono = self.s.mono;
        let m = &mut *self.moves;
        let refs = [m.refs[0][c], m.refs[1][c]];
        for l in 0..2 {
            if refs[l] >= 0 {
                let r = self.lists[l].get(refs[l] as usize)?;
                take(&r.pic, (px, py), size, m.mv[l][c], mono, &mut m.made[l]);
            }
        }
        let (first, second) = match refs.map(|r| r >= 0) {
            [true, true] => (0, Some(1)),
            [true, false] => (0, None),
            [false, true] => (1, None),
            _ => return None,
        };
        for k in 0..if mono { 1 } else { 3 } {
            let mix = match &self.mixing {
                Mixing::Even => None,
                Mixing::Said(s) => {
                    let of = |l: usize| s.of[l].get(refs[l] as usize).map(|w| w[k]);
                    let (a, b) = (of(first)?, if second.is_some() { of(1)? } else { (0, 0) });
                    let shift = s.shift[(k > 0) as usize];
                    let usual = (1 << shift, 0);
                    let plain = a == usual && (second.is_none() || b == usual);
                    (!plain).then_some(Mix { shift, weight: [a.0, b.0], offset: [a.1, b.1] })
                }
                Mixing::Time(parts) => {
                    let part = if second.is_some() { parts.get(refs[0] as usize)?[refs[1] as usize & 31] } else { 32 };
                    (part != 32).then_some(Mix { shift: 5, weight: [64 - part, part], offset: [0; 2] })
                }
            };
            let made = |l: usize| if k == 0 { &m.made[l].y[..] } else { &m.made[l].c[k - 1][..] };
            let b = second.map(made);
            if k == 0 {
                let stride = self.pic.w * 16;
                lay(&mut self.pic.y[py * stride + px..], stride, made(first), b, 16, size, mix);
            } else {
                let stride = self.pic.w * 8;
                lay(&mut self.pic.c[k - 1][py / 2 * stride + px / 2..], stride, made(first), b, 8, (size.0 / 2, size.1 / 2), mix);
            }
        }
        Some(())
    }
}
