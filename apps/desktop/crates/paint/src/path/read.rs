//! Paths written as text, the way SVG has them.

use super::{Path, Pt, Seg, pt};

impl Path {
    /// Read the `d` attribute of an SVG path.
    pub fn parse(d: &str) -> Path {
        let b = d.as_bytes();
        let mut i = 0;
        let mut out = Path::default();
        let (mut cur, mut start, mut ctrl) = (pt(0.0, 0.0), pt(0.0, 0.0), pt(0.0, 0.0));
        let (mut cmd, mut last) = (0u8, 0u8);
        let skip = |i: &mut usize| {
            while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
                *i += 1;
            }
        };
        let num = |i: &mut usize| -> Option<f32> {
            skip(i);
            number(b, i)
        };
        // Arc flags may be written without separators.
        let flag = |i: &mut usize| -> Option<bool> {
            skip(i);
            let v = *b.get(*i)?;
            *i += 1;
            Some(v == b'1')
        };
        loop {
            skip(&mut i);
            let Some(&c) = b.get(i) else { break };
            if c.is_ascii_alphabetic() {
                cmd = c;
                i += 1;
            } else if cmd == 0 {
                break;
            }
            let rel = cmd.is_ascii_lowercase();
            let o = if rel { cur } else { pt(0.0, 0.0) };
            macro_rules! n {
                () => {
                    match num(&mut i) {
                        Some(v) => v,
                        None => return out,
                    }
                };
            }
            macro_rules! p {
                () => {{
                    let x = n!();
                    let y = n!();
                    pt(o.x + x, o.y + y)
                }};
            }
            let up = cmd.to_ascii_uppercase();
            match up {
                b'M' => {
                    cur = p!();
                    start = cur;
                    out.0.push(Seg::Move(cur));
                    cmd = if rel { b'l' } else { b'L' };
                }
                b'L' => {
                    cur = p!();
                    out.0.push(Seg::Line(cur));
                }
                b'H' => {
                    cur.x = o.x + n!();
                    out.0.push(Seg::Line(cur));
                }
                b'V' => {
                    cur.y = o.y + n!();
                    out.0.push(Seg::Line(cur));
                }
                b'C' | b'S' => {
                    let c1 = if up == b'C' {
                        p!()
                    } else if matches!(last, b'C' | b'S') {
                        pt(2.0 * cur.x - ctrl.x, 2.0 * cur.y - ctrl.y)
                    } else {
                        cur
                    };
                    let c2 = p!();
                    let e = p!();
                    out.0.push(Seg::Cubic(c1, c2, e));
                    ctrl = c2;
                    cur = e;
                }
                b'Q' | b'T' => {
                    let c1 = if up == b'Q' {
                        p!()
                    } else if matches!(last, b'Q' | b'T') {
                        pt(2.0 * cur.x - ctrl.x, 2.0 * cur.y - ctrl.y)
                    } else {
                        cur
                    };
                    let e = p!();
                    out.0.push(Seg::Quad(c1, e));
                    ctrl = c1;
                    cur = e;
                }
                b'A' => {
                    let (rx, ry, rot) = (n!(), n!(), n!());
                    let (Some(large), Some(sweep)) = (flag(&mut i), flag(&mut i)) else { return out };
                    let e = p!();
                    arc(&mut out, cur, rx, ry, rot, large, sweep, e);
                    cur = e;
                }
                b'Z' => {
                    out.0.push(Seg::Close);
                    cur = start;
                    // Whatever follows needs a new command letter.
                    cmd = 0;
                }
                _ => return out,
            }
            last = up;
        }
        out
    }
}

/// A number as SVG writes them: "-.5e2" and "1.5.5" (two numbers) included.
pub fn number(b: &[u8], i: &mut usize) -> Option<f32> {
    let s = *i;
    if matches!(b.get(*i), Some(b'+' | b'-')) {
        *i += 1;
    }
    let (mut dot, mut any) = (false, false);
    while let Some(&c) = b.get(*i) {
        if c.is_ascii_digit() {
            any = true;
        } else if c == b'.' && !dot {
            dot = true;
        } else {
            break;
        }
        *i += 1;
    }
    if !any {
        *i = s;
        return None;
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        let mut j = *i + 1;
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if b.get(j).is_some_and(|c| c.is_ascii_digit()) {
            while b.get(j).is_some_and(|c| c.is_ascii_digit()) {
                j += 1;
            }
            *i = j;
        }
    }
    std::str::from_utf8(&b[s..*i]).ok()?.parse().ok()
}

#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Path, p0: Pt, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, p1: Pt) {
    let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
    if rx == 0.0 || ry == 0.0 || p0 == p1 {
        out.0.push(Seg::Line(p1));
        return;
    }
    let (sin, cos) = (rot as f64).to_radians().sin_cos();
    let (dx, dy) = ((p0.x - p1.x) as f64 / 2.0, (p0.y - p1.y) as f64 / 2.0);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let l = x * x / (rx * rx) + y * y / (ry * ry);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let (r2x, r2y) = (rx * rx, ry * ry);
    let q = ((r2x * r2y - r2x * y * y - r2y * x * x) / (r2x * y * y + r2y * x * x)).max(0.0).sqrt();
    let q = if large == sweep { -q } else { q };
    let (cx, cy) = (q * rx * y / ry, -q * ry * x / rx);
    let mx = cos * cx - sin * cy + (p0.x + p1.x) as f64 / 2.0;
    let my = sin * cx + cos * cy + (p0.y + p1.y) as f64 / 2.0;
    let a0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut da = ((-y - cy) / ry).atan2((-x - cx) / rx) - a0;
    let turn = std::f64::consts::TAU;
    if sweep && da < 0.0 {
        da += turn;
    } else if !sweep && da > 0.0 {
        da -= turn;
    }
    let n = (da.abs() / (turn / 4.0) - 1e-6).ceil().max(1.0) as usize;
    let step = da / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |ux: f64, uy: f64| {
        let (ux, uy) = (ux * rx, uy * ry);
        pt((cos * ux - sin * uy + mx) as f32, (sin * ux + cos * uy + my) as f32)
    };
    for i in 0..n {
        let (s0, c0) = (a0 + step * i as f64).sin_cos();
        let (s1, c1) = (a0 + step * (i + 1) as f64).sin_cos();
        let e = if i + 1 == n { p1 } else { at(c1, s1) };
        out.0.push(Seg::Cubic(at(c0 - k * s0, s0 + k * c0), at(c1 + k * s1, s1 - k * c1), e));
    }
}
