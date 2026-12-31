//! The outline of a line that has a width.

use super::{Poly, Pt, pt};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub struct Stroke {
    pub round_cap: bool,
    pub square_cap: bool,
    pub round_join: bool,
    pub bevel_join: bool,
    pub miter: f32,
}

impl Stroke {
    pub const ROUND: Stroke = Stroke { round_cap: true, square_cap: false, round_join: true, bevel_join: false, miter: 4.0 };
    pub const PLAIN: Stroke = Stroke { round_cap: false, square_cap: false, round_join: false, bevel_join: false, miter: 4.0 };
}

/// Cover a line with overlapping pieces that all wind the same way, so filling
/// them with the non-zero rule leaves no seams.
pub fn outline(polys: &[Poly], width: f32, st: Stroke) -> Vec<Poly> {
    let r = width / 2.0;
    let mut out = Vec::new();
    // Very long ones get by with coarser circles, and end somewhere.
    let coarse = polys.iter().map(|p| p.pts.len()).sum::<usize>() > 1 << 16;
    let left = Cell::new(1usize << 22);
    let mut push = |mut pts: Vec<Pt>| {
        let area: f32 = (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum();
        if area < 0.0 {
            pts.reverse();
        }
        left.set(left.get().saturating_sub(pts.len()));
        out.push(Poly { pts, closed: true });
    };
    let circle = |c: Pt| -> Vec<Pt> {
        let n = ((r * 3.0).sqrt() * 5.0).ceil().clamp(8.0, if coarse { 8.0 } else { 64.0 }) as usize;
        (0..n)
            .map(|i| {
                let (s, k) = (i as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
                pt(c.x + r * k, c.y + r * s)
            })
            .collect()
    };
    for p in polys {
        let mut v = p.pts.clone();
        v.dedup_by(|a, b| (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4);
        if p.closed && v.len() > 1 && (v[0].x - v[v.len() - 1].x).abs() < 1e-4 && (v[0].y - v[v.len() - 1].y).abs() < 1e-4 {
            v.pop();
        }
        if v.len() < 2 {
            if st.round_cap && !v.is_empty() {
                push(circle(v[0]));
            }
            continue;
        }
        let n = v.len();
        let count = if p.closed { n } else { n - 1 };
        let dir = |i: usize| {
            let (a, b) = (v[i % n], v[(i + 1) % n]);
            let l = (b.x - a.x).hypot(b.y - a.y);
            pt((b.x - a.x) / l, (b.y - a.y) / l)
        };
        for i in 0..count {
            if left.get() == 0 {
                break;
            }
            let (mut a, mut b, d) = (v[i], v[(i + 1) % n], dir(i));
            if st.square_cap && !p.closed {
                if i == 0 {
                    a = pt(a.x - d.x * r, a.y - d.y * r);
                }
                if i + 1 == count {
                    b = pt(b.x + d.x * r, b.y + d.y * r);
                }
            }
            let o = pt(-d.y * r, d.x * r);
            push(vec![pt(a.x + o.x, a.y + o.y), pt(b.x + o.x, b.y + o.y), pt(b.x - o.x, b.y - o.y), pt(a.x - o.x, a.y - o.y)]);
        }
        if st.round_cap && !p.closed {
            push(circle(v[0]));
            push(circle(v[n - 1]));
        }
        let joints = if p.closed { 0..n } else { 1..n - 1 };
        for i in joints {
            if left.get() == 0 {
                break;
            }
            let c = v[i];
            let (d0, d1) = (dir((i + n - 1) % n), dir(i));
            let cross = d0.x * d1.y - d0.y * d1.x;
            let dot = d0.x * d1.x + d0.y * d1.y;
            if cross.abs() < 1e-3 && dot > 0.0 {
                continue;
            }
            if st.round_join || (dot > 0.95 && r > 0.6) {
                if r > 0.4 {
                    push(circle(c));
                }
                continue;
            }
            // The gap opens on the outside of the turn.
            let side = if cross > 0.0 { -r } else { r };
            let a = pt(c.x - d0.y * side, c.y + d0.x * side);
            let b = pt(c.x - d1.y * side, c.y + d1.x * side);
            let sharp = 1.0 / ((1.0 + dot) / 2.0).max(1e-6).sqrt();
            if !st.bevel_join && sharp <= st.miter {
                let (mx, my) = ((a.x + b.x) / 2.0 - c.x, (a.y + b.y) / 2.0 - c.y);
                let l = mx.hypot(my).max(1e-6);
                let k = r * sharp / l;
                push(vec![c, a, pt(c.x + mx * k, c.y + my * k), b]);
            } else {
                push(vec![c, a, b]);
            }
        }
    }
    out
}

/// The pieces of lines that are dashed: how long those and the gaps are, where
/// that begins, and how much larger all of it is.
pub fn dashed(polys: Vec<Poly>, dash: &[f32], offset: f32, k: f32) -> Vec<Poly> {
    let dash: Vec<f32> = dash.iter().map(|d| (d * k).max(0.01)).collect();
    let mut out = Vec::new();
    // The same again for an odd count, and never an endless run through nothing.
    let all: f32 = dash.iter().sum::<f32>() * if dash.len() % 2 == 1 { 2.0 } else { 1.0 };
    let offset = if offset < 0.0 { offset + (-offset * k / all).ceil() * all / k } else { offset % (all / k) };
    for p in polys {
        let mut pts = p.pts;
        if p.closed {
            pts.push(pts[0]);
        }
        let mut i = 0;
        let mut left = offset * k;
        while left >= dash[i % dash.len()] {
            left -= dash[i % dash.len()];
            i += 1;
        }
        let mut left = dash[i % dash.len()] - left;
        let mut cur = vec![pts[0]];
        for w in pts.windows(2) {
            let (mut a, b) = (w[0], w[1]);
            loop {
                let l = (b.x - a.x).hypot(b.y - a.y);
                if l <= left {
                    left -= l;
                    cur.push(b);
                    break;
                }
                let t = left / l;
                a = pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                cur.push(a);
                if i % 2 == 0 {
                    out.push(Poly { pts: std::mem::take(&mut cur), closed: false });
                }
                cur = vec![a];
                i += 1;
                left = dash[i % dash.len()];
                if out.len() > 4000 {
                    return out;
                }
            }
        }
        if i % 2 == 0 && cur.len() > 1 {
            out.push(Poly { pts: cur, closed: false });
        }
    }
    out
}
