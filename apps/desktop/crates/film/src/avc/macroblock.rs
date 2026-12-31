//! Blocks of 16 x 16 pixels, one after another: what they are, and making them.

use std::rc::Rc;

use super::bits::Bits;
use super::cabac::Cabac;
use super::head::{Head, Kind, Weights};
use super::intra::{self, Near};
use super::motion::{Direct, Moves};
use super::params::{Pps, Scales, Sps};
use super::pic::Pic;
use super::tables::*;
use super::transform;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum What {
    /// From other pictures.
    #[default]
    Inter,
    /// From this one, in small blocks.
    Small,
    /// From this one, as a whole.
    Large,
    /// Bare pixels.
    Bare,
}

/// What is remembered of a block for those after it. The 4 x 4 blocks are in rows.
#[derive(Clone, Copy, Default)]
pub struct Mb {
    /// Which slice it is in, from 1, or 0 when it wasn't read.
    pub slice: u16,
    pub what: What,
    pub skip: bool,
    pub t8: bool,
    /// Which 8 x 8 were foretold without anything said about them, and with bit 4 all at once.
    pub direct: u8,
    pub qp: u8,
    pub qc: [u8; 2],
    /// Which 8 x 8 have coefficients, and from bit 4 how much the colours have.
    pub cbp: u8,
    /// Whether there are averages, for all three planes.
    pub dc: u8,
    /// Which 4 x 4 have coefficients.
    pub coded: u16,
    /// How many: brightness, then both colours.
    pub count: [u8; 24],
    pub modes: [u8; 16],
    pub color: u8,
    /// How far the movement was from what was guessed.
    pub off: [[[u8; 2]; 16]; 2],
}

pub enum Source<'a> {
    Bits(Bits<'a>),
    Packed(Box<Cabac<'a>>),
}

/// A picture to take from.
#[derive(Clone)]
pub struct Ref {
    pub pic: Rc<Pic>,
    pub long: bool,
}

/// How two pictures are mixed.
pub enum Mixing {
    Even,
    Said(Weights),
    /// The part of the second, by both numbers.
    Time(Vec<[i32; 32]>),
}

/// Reading one slice.
pub struct Slice<'a> {
    pub s: &'a Sps,
    pub p: &'a Pps,
    pub h: &'a Head,
    pub scales: &'a Scales,
    pub from: Source<'a>,
    pub pic: &'a mut Pic,
    pub mbs: &'a mut [Mb],
    pub lists: &'a [Vec<Ref>; 2],
    pub mixing: Mixing,
    pub number: u16,
    pub direct: Direct,
    pub qp: i32,
    /// Whether the block before changed it.
    pub turned: bool,
    pub at: usize,
    pub x: usize,
    pub y: usize,
    /// The block being made, and those at the left, above, and above at the right and left.
    pub mb: Mb,
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub c: Option<usize>,
    pub d: Option<usize>,
    pub moves: Box<Moves>,
    /// Blocks of 16 in the order they come, then those of the colours.
    pub coef: Box<[i16; 384]>,
}

/// Where the 4 x 4 blocks are, in the order they come.
pub const fn place(z: usize) -> (usize, usize) {
    (z & 1 | z >> 1 & 2, z >> 1 & 1 | z >> 2 & 2)
}

impl<'a> Slice<'a> {
    /// Up to the end of the slice, or to something that can't be.
    pub fn run(&mut self) -> Option<()> {
        self.at = self.h.first;
        let intra = self.h.kind == Kind::I;
        if let Source::Packed(_) = self.from {
            loop {
                self.begin()?;
                if !intra && self.skipped() {
                    self.skip()?;
                } else {
                    self.block()?;
                }
                self.finish();
                let Source::Packed(c) = &mut self.from else { return None };
                if c.end() {
                    return Some(());
                }
                if c.over() {
                    return None;
                }
            }
        }
        loop {
            if !intra {
                let run = self.bits()?.ue();
                for _ in 0..run {
                    self.begin()?;
                    self.skip()?;
                    self.finish();
                }
                if run > 0 && !self.bits()?.more() {
                    return Some(());
                }
            }
            self.begin()?;
            self.block()?;
            self.finish();
            let b = self.bits()?;
            if b.over() {
                return None;
            }
            if !b.more() {
                return Some(());
            }
        }
    }

    /// Nothing when the slice is packed.
    pub fn bits(&mut self) -> Option<&mut Bits<'a>> {
        match &mut self.from {
            Source::Bits(b) => Some(b),
            Source::Packed(_) => None,
        }
    }

    fn begin(&mut self) -> Option<()> {
        if self.at >= self.mbs.len() {
            return None;
        }
        let w = self.pic.w;
        (self.x, self.y) = (self.at % w, self.at / w);
        let at = self.at;
        let ok = |there: bool, back: usize| (there && self.mbs[at - back].slice == self.number).then(|| at - back);
        self.a = ok(self.x > 0, 1);
        self.b = ok(self.y > 0, w);
        self.c = ok(self.y > 0 && self.x + 1 < w, w - 1);
        self.d = ok(self.y > 0 && self.x > 0, w + 1);
        self.mb = Mb { slice: self.number, modes: [2; 16], ..Mb::default() };
        Some(())
    }

    fn finish(&mut self) {
        let mb = &mut self.mb;
        // Bare pixels count as the best there is, but leave the rest as it was.
        let qp = if mb.what == What::Bare { 0 } else { self.qp };
        mb.qp = qp as u8;
        mb.qc = self.p.color.map(|o| color_qp(qp + o));
        if mb.what != What::Inter {
            self.moves.none(self.pic, self.at);
        }
        self.mbs[self.at] = *mb;
        self.at += 1;
    }

    fn skip(&mut self) -> Option<()> {
        self.mb.skip = true;
        self.turned = false;
        self.load();
        if self.h.kind == Kind::B {
            self.mb.direct = 31;
            self.find_direct()?;
            (0..4).for_each(|i| self.put_direct(i));
        } else {
            let mv = self.guess_skip();
            self.moves.set(0, (0, 0), (4, 4), 0, mv);
        }
        self.store()?;
        self.foretell()
    }

    fn block(&mut self) -> Option<()> {
        let sort = self.sort()?;
        let n = match self.h.kind {
            Kind::I => sort,
            Kind::P if sort >= 5 => sort - 5,
            Kind::B if sort >= 23 => sort - 23,
            _ => return self.moved(sort),
        };
        match n {
            0 => self.small(),
            1..=24 => self.large(n - 1),
            25 => self.bare(),
            _ => None,
        }
    }

    // From other pictures.

    fn moved(&mut self, sort: u32) -> Option<()> {
        self.load();
        let fine = self.read_moves(sort)?;
        self.store()?;
        self.mb.cbp = self.read_cbp(false)?;
        if self.mb.cbp & 15 != 0 && self.p.t8 && fine {
            self.mb.t8 = self.read_t8()?;
        }
        self.foretell()?;
        if self.mb.cbp != 0 {
            self.read_qp()?;
            self.read_luma(false)?;
            self.read_color()?;
            self.add_luma();
            self.add_color();
        } else {
            self.turned = false;
        }
        Some(())
    }

    fn add_luma(&mut self) {
        let stride = self.pic.w * 16;
        let from = (self.y * stride + self.x) * 16;
        for z in 0..16 {
            let (bx, by) = place(z);
            let at = from + (by * stride + bx) * 4;
            if self.mb.t8 {
                if z & 3 == 0 && self.mb.coded >> (by * 4 + bx) & 1 != 0 {
                    transform::add8(&mut self.pic.y[at..], stride, &mut self.coef[z * 16..z * 16 + 64]);
                }
            } else if self.mb.coded >> (by * 4 + bx) & 1 != 0 {
                transform::add4(&mut self.pic.y[at..], stride, &mut self.coef[z * 16..z * 16 + 16]);
            }
        }
    }

    fn add_color(&mut self) {
        if self.mb.cbp >> 4 == 0 {
            return;
        }
        let stride = self.pic.w * 8;
        let from = (self.y * stride + self.x) * 8;
        for k in 0..2 {
            for i in 0..4 {
                let c = &mut self.coef[256 + k * 64 + i * 16..][..16];
                // Only an average, most of the time.
                if c[0] != 0 || self.mb.count[16 + k * 4 + i] != 0 {
                    transform::add4(&mut self.pic.c[k][from + (i / 2 * stride + i % 2) * 4..], stride, c);
                }
            }
        }
    }

    // From this picture.

    /// Whether a block beside this one may be used to foretell pixels.
    fn near(&self, n: Option<usize>) -> bool {
        n.is_some_and(|n| !self.p.constrained || self.mbs[n].what != What::Inter)
    }

    fn around(&self) -> Near {
        Near { left: self.near(self.a), top: self.near(self.b), corner: self.near(self.d), right: self.near(self.c) }
    }

    fn small(&mut self) -> Option<()> {
        self.mb.what = What::Small;
        if self.p.t8 {
            self.mb.t8 = self.read_t8()?;
        }
        let step = if self.mb.t8 { 4 } else { 1 };
        for z in (0..16).step_by(step) {
            let (bx, by) = place(z);
            let i = by * 4 + bx;
            let left = if bx > 0 { Some(self.mb.modes[i - 1]) } else { self.a.filter(|&n| self.near(Some(n))).map(|n| self.mbs[n].modes[i + 3]) };
            let top = if by > 0 { Some(self.mb.modes[i - 4]) } else { self.b.filter(|&n| self.near(Some(n))).map(|n| self.mbs[n].modes[i + 12]) };
            let likely = match (left, top) {
                (Some(l), Some(t)) => l.min(t),
                _ => 2,
            };
            let mode = match self.read_mode()? {
                None => likely,
                Some(m) => m + (m >= likely) as u8,
            };
            self.mb.modes[i] = mode;
            if step == 4 {
                for k in [1, 4, 5] {
                    self.mb.modes[i + k] = mode;
                }
            }
        }
        self.mb.color = self.read_color_mode()?;
        self.mb.cbp = self.read_cbp(true)?;
        if self.mb.cbp != 0 {
            self.read_qp()?;
            self.read_luma(false)?;
            self.read_color()?;
        } else {
            self.turned = false;
        }
        let near = self.around();
        let stride = self.pic.w * 16;
        let from = (self.y * stride + self.x) * 16;
        for z in (0..16).step_by(step) {
            let (bx, by) = place(z);
            let i = by * 4 + bx;
            let (n, last) = if step == 4 { (2, 2) } else { (1, 3) };
            let right = match (bx, by) {
                (x, 0) if x < last => near.top,
                (_, 0) => near.right,
                (x, _) if x == last => false,
                _ => !matches!(z, 3 | 11),
            };
            let here = Near {
                left: bx > 0 || near.left,
                top: by > 0 || near.top,
                corner: match (bx, by) {
                    (0, 0) => near.corner,
                    (0, _) => near.left,
                    (_, 0) => near.top,
                    _ => true,
                },
                right,
            };
            let at = from + (by * stride + bx) * 4;
            let mode = self.mb.modes[i];
            let coded = self.mb.coded >> i & 1 != 0;
            if n == 2 {
                intra::small::<8>(&mut self.pic.y, stride, at, mode, here)?;
                if coded {
                    transform::add8(&mut self.pic.y[at..], stride, &mut self.coef[z * 16..z * 16 + 64]);
                }
            } else {
                intra::small::<4>(&mut self.pic.y, stride, at, mode, here)?;
                if coded {
                    transform::add4(&mut self.pic.y[at..], stride, &mut self.coef[z * 16..z * 16 + 16]);
                }
            }
        }
        self.colors(near)
    }

    fn colors(&mut self, near: Near) -> Option<()> {
        if !self.s.mono {
            let stride = self.pic.w * 8;
            let at = (self.y * stride + self.x) * 8;
            for c in &mut self.pic.c {
                intra::color(c, stride, at, self.mb.color, near)?;
            }
            self.add_color();
        }
        Some(())
    }

    fn large(&mut self, n: u32) -> Option<()> {
        self.mb.what = What::Large;
        self.mb.color = self.read_color_mode()?;
        self.mb.cbp = ((n / 4 % 3) << 4) as u8 | if n >= 12 { 15 } else { 0 };
        if self.s.mono && self.mb.cbp >> 4 != 0 {
            return None;
        }
        self.read_qp()?;
        self.read_luma(true)?;
        self.read_color()?;
        let near = self.around();
        let stride = self.pic.w * 16;
        let from = (self.y * stride + self.x) * 16;
        intra::large(&mut self.pic.y, stride, from, (n % 4) as u8, near)?;
        let any = self.mb.dc & 1 != 0;
        for z in 0..16 {
            let (bx, by) = place(z);
            let c = &mut self.coef[z * 16..z * 16 + 16];
            if any && c[0] != 0 || self.mb.coded >> (by * 4 + bx) & 1 != 0 {
                transform::add4(&mut self.pic.y[from + (by * stride + bx) * 4..], stride, c);
            }
        }
        self.colors(near)
    }

    fn bare(&mut self) -> Option<()> {
        self.mb.what = What::Bare;
        self.turned = false;
        let n = if self.s.mono { 256 } else { 384 };
        let mut own = [0; 384];
        match &mut self.from {
            Source::Bits(b) => {
                b.align();
                for o in &mut own[..n] {
                    *o = b.get(8) as u8;
                }
            }
            Source::Packed(c) => own[..n].copy_from_slice(c.bare(n)?),
        }
        let stride = self.pic.w * 16;
        let from = (self.y * stride + self.x) * 16;
        for (row, o) in self.pic.y[from..].chunks_mut(stride).zip(own[..256].chunks_exact(16)) {
            row[..16].copy_from_slice(o);
        }
        if !self.s.mono {
            let stride = stride / 2;
            let from = (self.y * stride + self.x) * 8;
            for (c, o) in self.pic.c.iter_mut().zip(own[256..].chunks_exact(64)) {
                for (row, o) in c[from..].chunks_mut(stride).zip(o.chunks_exact(8)) {
                    row[..8].copy_from_slice(o);
                }
            }
        }
        self.mb.cbp = 0x2f;
        self.mb.dc = 7;
        self.mb.coded = 0xffff;
        self.mb.count = [16; 24];
        Some(())
    }
}

pub fn color_qp(qp: i32) -> u8 {
    let qp = qp.clamp(0, 51);
    if qp < 30 { qp as u8 } else { COLOR_QP[qp as usize - 30] }
}
