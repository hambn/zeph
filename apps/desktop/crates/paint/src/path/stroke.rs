//! The outline of a line that has a width.

use super::{Poly, Pt, pt};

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
        out.push(Poly { pts, closed: true });
    };
    let circle = |c: Pt| -> Vec<Pt> {
        let n = ((r * 3.0).sqrt() * 5.0).ceil().clamp(8.0, 64.0) as usize;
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
