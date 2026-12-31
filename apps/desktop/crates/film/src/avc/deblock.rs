//! Making the edges between blocks less visible, once a whole picture is read.

use super::macroblock::{Mb, What};
use super::pic::Pic;
use super::tables::{ALPHA, BETA, TC0};

/// What a slice says of its edges.
#[derive(Clone, Copy)]
pub struct Edges {
    pub filter: u32,
    pub alpha: i32,
    pub beta: i32,
}

pub fn picture(pic: &mut Pic, mbs: &[Mb], slices: &[Edges], mono: bool) {
    for at in 0..mbs.len() {
        let mb = &mbs[at];
        let Some(e) = (mb.slice as usize).checked_sub(1).and_then(|s| slices.get(s)) else { continue };
        if e.filter == 1 {
            continue;
        }
        let near = |there: bool, n: usize| {
            let ok = there && (e.filter == 0 || mbs[n].slice == mb.slice);
            ok.then(|| &mbs[n])
        };
        let left = near(!at.is_multiple_of(pic.w), at.wrapping_sub(1));
        let top = near(at >= pic.w, at.wrapping_sub(pic.w));
        block(pic, at, mb, left, true, e, mono);
        block(pic, at, mb, top, false, e, mono);
    }
}

/// How much is done at each four pixels of an edge.
type Force = [u8; 4];

/// All edges of a block in one direction.
fn block(pic: &mut Pic, at: usize, mb: &Mb, near: Option<&Mb>, upright: bool, e: &Edges, mono: bool) {
    let (x, y) = (at % pic.w, at / pic.w);
    let stride = pic.w * 16;
    let start = y * 16 * stride + x * 16;
    let intra = mb.what != What::Inter;
    for edge in 0..4 {
        let other = if edge == 0 {
            let Some(n) = near else { continue };
            n
        } else {
            mb
        };
        if mb.t8 && edge & 1 == 1 {
            continue;
        }
        let force: Force = if intra || other.what != What::Inter { [if edge == 0 { 4 } else { 3 }; 4] } else { motion(pic, (x, y), mb, other, edge, upright) };
        if force == [0; 4] {
            continue;
        }
        let (step, along) = if upright { (1, stride) } else { (stride, 1) };
        let qp = (mb.qp as i32 + other.qp as i32 + 1) >> 1;
        luma(&mut pic.y, start + edge * 4 * step, step, along, &force, &Line::new(qp, e));
        if mono || edge & 1 == 1 {
            continue;
        }
        let cs = stride / 2;
        let from = y * 8 * cs + x * 8;
        let (step, along) = if upright { (1, cs) } else { (cs, 1) };
        for (k, c) in pic.c.iter_mut().enumerate() {
            let qp = (mb.qc[k] as i32 + other.qc[k] as i32 + 1) >> 1;
            color(c, from + edge * 2 * step, step, along, &force, &Line::new(qp, e));
        }
    }
}

/// 2 where a block has something of its own, 1 where the two sides come from different places.
fn motion(pic: &Pic, (x, y): (usize, usize), mb: &Mb, other: &Mb, edge: usize, upright: bool) -> Force {
    let wide = pic.w * 4;
    std::array::from_fn(|i| {
        let (bx, by) = if upright { (edge, i) } else { (i, edge) };
        let q = by * 4 + bx;
        let p = match (edge, upright) {
            (0, true) => q + 3,
            (0, false) => q + 12,
            (_, true) => q - 1,
            (_, false) => q - 4,
        };
        if mb.coded >> q & 1 != 0 || other.coded >> p & 1 != 0 {
            return 2;
        }
        let q = (y * 4 + by) * wide + x * 4 + bx;
        let p = if upright { q - 1 } else { q - wide };
        let who = |at: usize| {
            let at = at / wide / 2 * (wide / 2) + at % wide / 2;
            [pic.who[0][at], pic.who[1][at]]
        };
        let far = |a: usize, b: usize| {
            let (a, b) = (pic.mv[a][p], pic.mv[b][q]);
            (a[0] as i32 - b[0] as i32).abs() >= 4 || (a[1] as i32 - b[1] as i32).abs() >= 4
        };
        let (a, b) = (who(p), who(q));
        let straight = || far(0, 0) || far(1, 1);
        let crossed = || far(0, 1) || far(1, 0);
        (match (a == b, a == [b[1], b[0]]) {
            (true, true) => straight() && crossed(),
            (true, false) => straight(),
            (false, true) => crossed(),
            _ => true,
        }) as u8
    })
}

/// From how large a difference on an edge stays, because it belongs to the picture.
struct Line {
    alpha: i32,
    beta: i32,
    at: usize,
}

impl Line {
    fn new(qp: i32, e: &Edges) -> Line {
        let at = (qp + e.alpha).clamp(0, 51) as usize;
        Line { alpha: ALPHA[at] as i32, beta: BETA[(qp + e.beta).clamp(0, 51) as usize] as i32, at }
    }
}

fn luma(px: &mut [u8], start: usize, step: usize, along: usize, force: &Force, l: &Line) {
    if l.alpha == 0 || l.beta == 0 {
        return;
    }
    for (k, &f) in force.iter().enumerate() {
        if f == 0 {
            continue;
        }
        let most = if f < 4 { TC0[f as usize - 1][l.at] as i32 } else { 0 };
        for i in 0..4 {
            let at = start + (k * 4 + i) * along;
            let g = |o: usize| px[at + o * step - 4 * step] as i32;
            let (p3, p2, p1, p0, q0, q1, q2, q3) = (g(0), g(1), g(2), g(3), g(4), g(5), g(6), g(7));
            if (p0 - q0).abs() >= l.alpha || (p1 - p0).abs() >= l.beta || (q1 - q0).abs() >= l.beta {
                continue;
            }
            let (ap, aq) = ((p2 - p0).abs() < l.beta, (q2 - q0).abs() < l.beta);
            let mut set = |o: usize, v: i32| px[at + o * step - 4 * step] = v as u8;
            if f < 4 {
                let t = most + ap as i32 + aq as i32;
                let d = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-t, t);
                set(3, (p0 + d).clamp(0, 255));
                set(4, (q0 - d).clamp(0, 255));
                if ap {
                    set(2, p1 + ((p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1).clamp(-most, most));
                }
                if aq {
                    set(5, q1 + ((q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1).clamp(-most, most));
                }
                continue;
            }
            let small = (p0 - q0).abs() < (l.alpha >> 2) + 2;
            if ap && small {
                set(3, (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3);
                set(2, (p2 + p1 + p0 + q0 + 2) >> 2);
                set(1, (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3);
            } else {
                set(3, (2 * p1 + p0 + q1 + 2) >> 2);
            }
            if aq && small {
                set(4, (p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3);
                set(5, (p0 + q0 + q1 + q2 + 2) >> 2);
                set(6, (2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3);
            } else {
                set(4, (2 * q1 + q0 + p1 + 2) >> 2);
            }
        }
    }
}

fn color(px: &mut [u8], start: usize, step: usize, along: usize, force: &Force, l: &Line) {
    if l.alpha == 0 || l.beta == 0 {
        return;
    }
    for (k, &f) in force.iter().enumerate() {
        if f == 0 {
            continue;
        }
        for i in 0..2 {
            let at = start + (k * 2 + i) * along;
            let g = |o: usize| px[at + o * step - 2 * step] as i32;
            let (p1, p0, q0, q1) = (g(0), g(1), g(2), g(3));
            if (p0 - q0).abs() >= l.alpha || (p1 - p0).abs() >= l.beta || (q1 - q0).abs() >= l.beta {
                continue;
            }
            let (p, q) = if f < 4 {
                let t = TC0[f as usize - 1][l.at] as i32 + 1;
                let d = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-t, t);
                ((p0 + d).clamp(0, 255), (q0 - d).clamp(0, 255))
            } else {
                ((2 * p1 + p0 + q1 + 2) >> 2, (2 * q1 + q0 + p1 + 2) >> 2)
            };
            px[at - step] = p as u8;
            px[at] = q as u8;
        }
    }
}
