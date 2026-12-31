//! What comes before the blocks of a slice, a part of a picture that is read by itself.

use super::bits::Bits;
use super::params::{Order, Pps, Sps};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// From one picture before.
    P,
    /// From two.
    B,
    /// From none.
    I,
}

/// What to do with the pictures that are kept.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Forget(i32),
    ForgetLong(u32),
    Lengthen(i32, u32),
    Limit(u32),
    ForgetAll,
    KeepLong(u32),
}

/// How much of a picture is taken, and what is added.
#[derive(Clone)]
pub struct Weights {
    pub shift: [u32; 2],
    /// For each list and picture: brightness and both colours.
    pub of: [Vec<[(i32, i32); 3]>; 2],
}

pub struct Head {
    pub first: usize,
    pub kind: Kind,
    /// Whether later pictures are made from this one.
    pub kept: bool,
    /// Whether everything begins anew.
    pub idr: bool,
    pub num: i32,
    pub low: i32,
    pub delta: [i32; 2],
    pub redundant: bool,
    pub spatial: bool,
    pub active: [usize; 2],
    pub moves: [Vec<(u32, u32)>; 2],
    pub weights: Option<Weights>,
    /// None for the usual way, by age.
    pub marks: Option<Vec<Mark>>,
    pub long: bool,
    pub start: usize,
    pub qp: i32,
    /// 0 for all edges, 1 for none, 2 for those inside the slice.
    pub filter: u32,
    pub alpha: i32,
    pub beta: i32,
}

/// The number of the settings a slice wants, before the rest can be read.
pub fn wants(b: &Bits) -> u32 {
    let mut b = b.clone();
    b.ue();
    b.ue();
    b.ue()
}

impl Head {
    pub fn read(b: &mut Bits, unit: u8, s: &Sps, p: &Pps) -> Option<Head> {
        let (idr, kept) = (unit & 31 == 5, unit >> 5 & 3 != 0);
        let first = b.ue() as usize;
        let kind = match b.ue() {
            0 | 5 => Kind::P,
            1 | 6 => Kind::B,
            2 | 7 => Kind::I,
            _ => return None,
        };
        b.ue();
        let num = b.get(s.num_bits) as i32;
        // Half a picture.
        if !s.whole && b.flag() {
            return None;
        }
        if idr {
            b.ue();
        }
        let (mut low, mut delta) = (0, [0; 2]);
        match &s.order {
            Order::Low { bits } => {
                low = b.get(*bits) as i32;
                if p.bottom {
                    delta[1] = b.se();
                }
            }
            Order::Cycle { zero: false, .. } => {
                delta[0] = b.se();
                if p.bottom {
                    delta[1] = b.se();
                }
            }
            _ => {}
        }
        let redundant = p.redundant && b.ue() > 0;
        let spatial = kind == Kind::B && b.flag();
        let mut active = p.refs;
        if kind != Kind::I && b.flag() {
            active[0] = b.ue() as usize + 1;
            if kind == Kind::B {
                active[1] = b.ue() as usize + 1;
            }
        }
        let used = match kind {
            Kind::I => 0,
            Kind::P => 1,
            Kind::B => 2,
        };
        for (i, a) in active.iter_mut().enumerate() {
            if i >= used {
                *a = 0;
            } else if *a > 32 {
                return None;
            }
        }
        let mut moves = [Vec::new(), Vec::new()];
        for m in &mut moves[..used] {
            if b.flag() {
                loop {
                    let how = b.ue();
                    if how == 3 {
                        break;
                    }
                    if how > 3 || m.len() > 66 || b.over() {
                        return None;
                    }
                    m.push((how, b.ue()));
                }
            }
        }
        let weighed = kind == Kind::P && p.weighted || kind == Kind::B && p.bipred == 1;
        let weights = if weighed { Some(Weights::read(b, s.mono, &active)?) } else { None };
        let (mut marks, mut long) = (None, false);
        if kept && idr {
            b.skip(1);
            long = b.flag();
        } else if kept && b.flag() {
            let mut all = Vec::new();
            loop {
                all.push(match b.ue() {
                    0 => break,
                    1 => Mark::Forget(b.ue().min(1 << 20) as i32 + 1),
                    2 => Mark::ForgetLong(b.ue()),
                    3 => Mark::Lengthen(b.ue().min(1 << 20) as i32 + 1, b.ue()),
                    4 => Mark::Limit(b.ue()),
                    5 => Mark::ForgetAll,
                    6 => Mark::KeepLong(b.ue()),
                    _ => return None,
                });
                if all.len() > 66 || b.over() {
                    return None;
                }
            }
            marks = Some(all);
        }
        let start = if p.cabac && kind != Kind::I { b.ue() as usize + 1 } else { 0 };
        let qp = p.qp.wrapping_add(b.se());
        let (mut filter, mut alpha, mut beta) = (0, 0, 0);
        if p.filter {
            filter = b.ue();
            if filter != 1 {
                alpha = b.se().clamp(-6, 6) * 2;
                beta = b.se().clamp(-6, 6) * 2;
            }
        }
        if b.over() || start > 3 || filter > 2 || !(0..52).contains(&qp) || first >= s.w * s.h {
            return None;
        }
        Some(Head { first, kind, kept, idr, num, low, delta, redundant, spatial, active, moves, weights, marks, long, start, qp, filter, alpha, beta })
    }
}

impl Weights {
    fn read(b: &mut Bits, mono: bool, active: &[usize; 2]) -> Option<Weights> {
        let shift = [b.ue(), if mono { 0 } else { b.ue() }];
        if shift[0] > 7 || shift[1] > 7 {
            return None;
        }
        let mut of = [Vec::new(), Vec::new()];
        for (l, &n) in of.iter_mut().zip(active) {
            for _ in 0..n {
                let mut w = [(1 << shift[0], 0), (1 << shift[1], 0), (1 << shift[1], 0)];
                if b.flag() {
                    w[0] = (b.se(), b.se());
                }
                if !mono && b.flag() {
                    w[1] = (b.se(), b.se());
                    w[2] = (b.se(), b.se());
                }
                if w.iter().any(|&(w, o)| !(-128..=128).contains(&w) || !(-128..=127).contains(&o)) {
                    return None;
                }
                l.push(w);
            }
        }
        Some(Weights { shift, of })
    }
}
