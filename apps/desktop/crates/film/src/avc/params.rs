//! What holds for a whole film or many of its pictures: sizes, limits, scales.

use super::bits::Bits;
use super::tables::*;

/// No side is longer, in blocks of 16: as much as the highest level allows for any shape we show.
const SIDE: u32 = 512;
/// Nor are there more blocks than in a picture of 8192 x 4320.
const BLOCKS: u32 = 139_264;

#[derive(Clone, PartialEq)]
pub enum List {
    /// As the one before it, or as the film says.
    Same,
    Usual,
    Own([u8; 64]),
}

#[derive(Clone, PartialEq)]
pub struct Sps {
    pub id: u32,
    pub level: u8,
    /// In blocks of 16.
    pub w: usize,
    pub h: usize,
    /// Left, right, top and bottom, in pixels that are not to be seen.
    pub crop: [usize; 4],
    pub mono: bool,
    pub whole: bool,
    pub num_bits: u32,
    pub order: Order,
    pub refs: usize,
    pub gaps: bool,
    pub corners: bool,
    pub lists: Option<Vec<List>>,
    /// The shape of a pixel.
    pub aspect: (u32, u32),
    pub full: bool,
    pub matrix: u8,
    pub reorder: Option<usize>,
}

/// How the order in which pictures are seen is written.
#[derive(Clone, PartialEq)]
pub enum Order {
    Low { bits: u32 },
    Cycle { zero: bool, other: i32, between: i32, steps: Vec<i32> },
    AsRead,
}

#[derive(Clone, PartialEq)]
pub struct Pps {
    pub id: u32,
    pub sps: u32,
    pub cabac: bool,
    pub bottom: bool,
    pub refs: [usize; 2],
    pub weighted: bool,
    pub bipred: u32,
    pub qp: i32,
    pub color: [i32; 2],
    pub filter: bool,
    pub constrained: bool,
    pub redundant: bool,
    pub t8: bool,
    pub lists: Option<Vec<List>>,
}

fn lists(b: &mut Bits, n: usize) -> Vec<List> {
    let mut all = Vec::with_capacity(n);
    for i in 0..n {
        if !b.flag() {
            all.push(List::Same);
            continue;
        }
        let size = if i < 6 { 16 } else { 64 };
        let mut l = [0; 64];
        let (mut last, mut next) = (8i32, 8i32);
        let mut usual = false;
        for j in 0..size {
            if next != 0 {
                next = (last.wrapping_add(b.se())) & 255;
                if j == 0 && next == 0 {
                    usual = true;
                    break;
                }
            }
            if next != 0 {
                last = next;
            }
            l[j] = last as u8;
        }
        all.push(if usual { List::Usual } else { List::Own(l) });
    }
    all
}

impl Sps {
    /// Nothing when it is a kind of film that is not read here.
    pub fn read(b: &mut Bits) -> Option<Sps> {
        let profile = b.get(8);
        let limits = b.get(8);
        let mut level = b.get(8) as u8;
        if level == 11 && limits & 0x10 != 0 && matches!(profile, 66 | 77 | 88) {
            level = 10;
        }
        let id = b.ue();
        let mut mono = false;
        let mut all = None;
        if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
            let color = b.ue();
            let depth = (b.ue(), b.ue());
            if color > 1 || depth != (0, 0) || b.flag() {
                return None;
            }
            mono = color == 0;
            if b.flag() {
                all = Some(lists(b, 8));
            }
        }
        let num_bits = b.ue() + 4;
        let order = match b.ue() {
            0 => Order::Low { bits: b.ue() + 4 },
            1 => {
                let (zero, other, between) = (b.flag(), b.se(), b.se());
                let n = b.ue();
                if n > 255 {
                    return None;
                }
                Order::Cycle { zero, other, between, steps: (0..n).map(|_| b.se()).collect() }
            }
            2 => Order::AsRead,
            _ => return None,
        };
        let refs = b.ue() as usize;
        let gaps = b.flag();
        let (w, h) = (b.ue().checked_add(1)?, b.ue().checked_add(1)?);
        let whole = b.flag();
        // Half pictures, block by block.
        if !whole && b.flag() {
            return None;
        }
        let corners = b.flag();
        if w > SIDE || h > SIDE {
            return None;
        }
        let h = if whole { h } else { h * 2 };
        let low = matches!(order, Order::Low { bits } if bits > 16);
        if w * h > BLOCKS || refs > 16 || num_bits > 16 || low || id > 31 {
            return None;
        }
        let mut crop = [0; 4];
        if b.flag() {
            let (x, y) = if mono { (1, 1) } else { (2, 2) };
            let y = if whole { y } else { y * 2 };
            for (i, c) in crop.iter_mut().enumerate() {
                *c = (b.ue() as usize).checked_mul(if i < 2 { x } else { y })?;
            }
            if crop[0].checked_add(crop[1])? >= w as usize * 16 || crop[2].checked_add(crop[3])? >= h as usize * 16 {
                return None;
            }
        }
        let mut s = Sps {
            id,
            level,
            w: w as usize,
            h: h as usize,
            crop,
            mono,
            whole,
            num_bits,
            order,
            refs,
            gaps,
            corners,
            lists: all,
            aspect: (1, 1),
            full: false,
            matrix: 2,
            reorder: None,
        };
        if b.over() {
            return None;
        }
        if b.flag() {
            s.seen(b);
        }
        Some(s)
    }

    /// What helps to show it. A file that ends in here still plays.
    fn seen(&mut self, b: &mut Bits) {
        if b.flag() {
            let kind = b.get(8) as usize;
            #[rustfmt::skip]
            const SHAPES: [(u32, u32); 17] = [
                (1, 1), (1, 1), (12, 11), (10, 11), (16, 11), (40, 33), (24, 11), (20, 11), (32, 11), (80, 33), (18, 11), (15, 11),
                (64, 33), (160, 99), (4, 3), (3, 2), (2, 1),
            ];
            let a = if kind == 255 { (b.get(16), b.get(16)) } else { *SHAPES.get(kind).unwrap_or(&(1, 1)) };
            if a.0 > 0 && a.1 > 0 && !b.over() {
                self.aspect = a;
            }
        }
        if b.flag() {
            b.skip(1);
        }
        if b.flag() {
            b.skip(3);
            self.full = b.flag();
            if b.flag() {
                b.skip(16);
                self.matrix = b.get(8) as u8;
            }
        }
        if b.flag() {
            b.ue();
            b.ue();
        }
        if b.flag() {
            b.skip(65);
        }
        let mut buffers = false;
        for _ in 0..2 {
            if b.flag() {
                buffers = true;
                let n = b.ue().min(31) + 1;
                b.skip(8);
                for _ in 0..n {
                    b.ue();
                    b.ue();
                    b.skip(1);
                }
                b.skip(20);
            }
        }
        if buffers {
            b.skip(1);
        }
        b.skip(1);
        if b.flag() {
            b.skip(1);
            for _ in 0..4 {
                b.ue();
            }
            let n = b.ue() as usize;
            if !b.over() && n <= 16 {
                self.reorder = Some(n);
            }
        }
    }

    /// How many pictures may be kept at once, by the level.
    pub fn kept(&self) -> usize {
        let blocks = match self.level {
            0..=10 => 396,
            11 => 900,
            12..=20 => 2376,
            21 => 4752,
            22..=30 => 8100,
            31 => 18000,
            32 => 20480,
            40 | 41 => 32768,
            42 => 34816,
            50 => 110_400,
            51 | 52 => 184_320,
            _ => 696_320,
        };
        (blocks / (self.w * self.h)).clamp(1, 16)
    }
}

impl Pps {
    pub fn read(b: &mut Bits) -> Option<Pps> {
        let (id, sps) = (b.ue(), b.ue());
        let (cabac, bottom) = (b.flag(), b.flag());
        // Several groups of blocks in one picture: nothing makes such films.
        if b.ue() != 0 {
            return None;
        }
        let refs = [b.ue().min(99) as usize + 1, b.ue().min(99) as usize + 1];
        let (weighted, bipred) = (b.flag(), b.get(2));
        let qp = b.se().wrapping_add(26);
        b.se();
        let first = b.se();
        let (filter, constrained, redundant) = (b.flag(), b.flag(), b.flag());
        let mut p = Pps { id, sps, cabac, bottom, refs, weighted, bipred, qp, color: [first; 2], filter, constrained, redundant, t8: false, lists: None };
        if b.over() || id > 255 || sps > 31 || refs[0] > 32 || refs[1] > 32 || !(0..52).contains(&qp) {
            return None;
        }
        if b.more() {
            p.t8 = b.flag();
            if b.flag() {
                p.lists = Some(lists(b, if p.t8 { 8 } else { 6 }));
            }
            p.color[1] = b.se();
        }
        let ok = |c: &i32| (-12..=12).contains(c);
        (p.color.iter().all(ok) && !b.over()).then_some(p)
    }
}

/// What every coefficient is multiplied by: by the list, the remainder of the quantizer, and its place.
pub struct Scales {
    pub four: [[[u16; 16]; 6]; 6],
    pub eight: [[[u16; 64]; 6]; 2],
}

/// The lists, with those not given taken from the one before, or from `back`.
fn settle(all: &[List], back: &[[u8; 64]; 8]) -> [[u8; 64]; 8] {
    let mut out = *back;
    for i in 0..8 {
        out[i] = match all.get(i).unwrap_or(&List::Same) {
            List::Own(l) => *l,
            List::Usual => usual(i),
            List::Same if matches!(i, 0 | 3 | 6 | 7) => back[i],
            List::Same => out[i - 1],
        };
    }
    out
}

fn usual(i: usize) -> [u8; 64] {
    if i >= 6 {
        return USUAL8[i - 6];
    }
    let mut l = [0; 64];
    l[..16].copy_from_slice(&USUAL4[i / 3]);
    l
}

impl Scales {
    pub fn new(s: &Sps, p: &Pps) -> Scales {
        let mut l = [[16; 64]; 8];
        let usual = std::array::from_fn(usual);
        if let Some(all) = &s.lists {
            l = settle(all, &usual);
        }
        if let Some(all) = &p.lists {
            l = settle(all, if s.lists.is_some() { &l } else { &usual });
        }
        let mut out = Scales { four: [[[0; 16]; 6]; 6], eight: [[[0; 64]; 6]; 2] };
        for (i, l) in l.iter().enumerate() {
            for m in 0..6 {
                if i < 6 {
                    for (k, &at) in ZIGZAG4.iter().enumerate() {
                        let (y, x) = (at / 4, at % 4);
                        let v = if y % 2 == 0 && x % 2 == 0 {
                            0
                        } else if y % 2 == 1 && x % 2 == 1 {
                            1
                        } else {
                            2
                        };
                        out.four[i][m][at as usize] = l[k] as u16 * NORM4[m][v] as u16;
                    }
                } else {
                    for (k, &at) in ZIGZAG8.iter().enumerate() {
                        let v = match (at / 8 % 4, at % 4) {
                            (0, 0) => 0,
                            (1 | 3, 1 | 3) => 1,
                            (2, 2) => 2,
                            (0, 1 | 3) | (1 | 3, 0) => 3,
                            (0, 2) | (2, 0) => 4,
                            _ => 5,
                        };
                        out.eight[i - 6][m][at as usize] = l[k] as u16 * NORM8[m][v] as u16;
                    }
                }
            }
        }
        out
    }
}
