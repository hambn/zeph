//! One file for every weight: how its outlines move.

use super::Font;
use super::bytes::{f2dot14, i16_at, u16_at, u32_at};
use super::outline::Point;

impl Font {
    pub(super) fn axes(&self, weight: f32) -> Vec<f32> {
        let (Some(t), true) = (self.table(b"fvar"), self.tables.contains_key(b"gvar")) else { return Vec::new() };
        let d = &self.data[..];
        let fixed = |i: usize| u32_at(d, i) as i32 as f32 / 65536.0;
        let (at, n, size) = (t + u16_at(d, t + 4), u16_at(d, t + 8), u16_at(d, t + 10));
        let mut out: Vec<f32> = (0..n)
            .map(|i| {
                let r = at + i * size;
                let (min, def, max) = (fixed(r + 4), fixed(r + 8), fixed(r + 12));
                let v = if d.get(r..r + 4) == Some(b"wght") { weight.clamp(min, max) } else { def };
                if v < def { (v - def) / (def - min) } else if v > def { (v - def) / (max - def) } else { 0.0 }
            })
            .collect();
        if let Some(a) = self.table(b"avar") {
            let mut i = a + 8;
            for v in &mut out {
                let n = u16_at(d, i);
                i += 2;
                for k in 1..n {
                    let (x0, y0) = (f2dot14(d, i + (k - 1) * 4), f2dot14(d, i + (k - 1) * 4 + 2));
                    let (x1, y1) = (f2dot14(d, i + k * 4), f2dot14(d, i + k * 4 + 2));
                    if *v >= x0 && *v <= x1 && x1 > x0 {
                        *v = y0 + (*v - x0) / (x1 - x0) * (y1 - y0);
                        break;
                    }
                }
                i += n * 4;
            }
        }
        if out.iter().all(|v| *v == 0.0) { Vec::new() } else { out }
    }

    /// Move points to where the chosen weight puts them. The last four are the
    /// phantom points that carry the side bearings and advance.
    pub(super) fn vary(&self, g: u16, pts: &mut [Point], ends: &[usize]) -> Option<()> {
        let d = &self.data[..];
        let t = self.table(b"gvar")?;
        let axes = u16_at(d, t + 4);
        let shared = t + u32_at(d, t + 8);
        let base = t + u32_at(d, t + 16);
        let i = t + 20 + g as usize * if u16_at(d, t + 14) & 1 != 0 { 4 } else { 2 };
        let (a, b) = if u16_at(d, t + 14) & 1 != 0 {
            (u32_at(d, i), u32_at(d, i + 4))
        } else {
            (u16_at(d, i) * 2, u16_at(d, i + 2) * 2)
        };
        if b <= a || axes != self.coords.len() {
            return None;
        }
        let v = d.get(base + a..base + b)?;
        let count = u16_at(v, 0);
        let mut data = u16_at(v, 2);
        let n = pts.len();
        let original: Vec<Point> = pts.to_vec();
        let common = if count & 0x8000 != 0 { packed_points(v, &mut data) } else { None };
        let mut h = 4;
        for _ in 0..count & 0xfff {
            let (size, index) = (u16_at(v, h), u16_at(v, h + 2));
            h += 4;
            let tuple = |v: &[u8], at: usize| -> Vec<f32> { (0..axes).map(|k| f2dot14(v, at + k * 2)).collect() };
            let peak = if index & 0x8000 != 0 {
                h += axes * 2;
                tuple(v, h - axes * 2)
            } else {
                tuple(d, shared + (index & 0xfff) * axes * 2)
            };
            let bounds = (index & 0x4000 != 0).then(|| {
                h += axes * 4;
                (tuple(v, h - axes * 4), tuple(v, h - axes * 2))
            });
            let mut k = 1.0;
            for (i, &c) in self.coords.iter().enumerate() {
                let p = peak[i];
                if p == 0.0 {
                    continue;
                }
                let (lo, hi) = bounds.as_ref().map_or((p.min(0.0), p.max(0.0)), |b| (b.0[i], b.1[i]));
                k *= if c == p {
                    1.0
                } else if c <= lo || c >= hi {
                    0.0
                } else if c < p {
                    (c - lo) / (p - lo)
                } else {
                    (hi - c) / (hi - p)
                };
            }
            let mut at = data;
            data += size;
            if k == 0.0 {
                continue;
            }
            let own = if index & 0x2000 != 0 { packed_points(v, &mut at) } else { common.clone() };
            let m = own.as_ref().map_or(n, |p| p.len());
            let dx = packed_deltas(v, &mut at, m);
            let dy = packed_deltas(v, &mut at, m);
            match own {
                None => {
                    for (i, p) in pts.iter_mut().enumerate() {
                        p.x += dx[i] * k;
                        p.y += dy[i] * k;
                    }
                }
                Some(list) => {
                    let mut delta: Vec<Option<(f32, f32)>> = vec![None; n];
                    for (i, &p) in list.iter().enumerate() {
                        if p < n {
                            delta[p] = Some((dx[i], dy[i]));
                        }
                    }
                    let mut s = 0;
                    for &e in ends {
                        spread(&original[s..=e], &mut delta[s..=e]);
                        s = e + 1;
                    }
                    for (p, d) in pts.iter_mut().zip(&delta) {
                        if let Some(d) = d {
                            p.x += d.0 * k;
                            p.y += d.1 * k;
                        }
                    }
                }
            }
        }
        Some(())
    }
}

/// Point numbers a variation applies to; `None` means all of them.
fn packed_points(v: &[u8], i: &mut usize) -> Option<Vec<usize>> {
    let b = |i: &mut usize| {
        *i += 1;
        v.get(*i - 1).copied().unwrap_or(0) as usize
    };
    let mut n = b(i);
    if n == 0 {
        return None;
    }
    if n & 0x80 != 0 {
        n = (n & 0x7f) << 8 | b(i);
    }
    let mut out = Vec::with_capacity(n);
    let mut p = 0;
    while out.len() < n && *i < v.len() {
        let c = b(i);
        for _ in 0..(c & 0x7f) + 1 {
            p += if c & 0x80 != 0 { b(i) << 8 | b(i) } else { b(i) };
            out.push(p);
        }
    }
    Some(out)
}

fn packed_deltas(v: &[u8], i: &mut usize, n: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let Some(&c) = v.get(*i) else { break };
        *i += 1;
        for _ in 0..(c & 0x3f) + 1 {
            if c & 0x80 != 0 {
                out.push(0.0);
            } else if c & 0x40 != 0 {
                out.push(i16_at(v, *i));
                *i += 2;
            } else {
                out.push(v.get(*i).copied().unwrap_or(0) as i8 as f32);
                *i += 1;
            }
        }
    }
    out.resize(n, 0.0);
    out
}

/// Points a variation leaves out follow their neighbours on the same contour.
fn spread(orig: &[Point], delta: &mut [Option<(f32, f32)>]) {
    let n = orig.len();
    let known: Vec<usize> = (0..n).filter(|&i| delta[i].is_some()).collect();
    if known.is_empty() || known.len() == n {
        return;
    }
    let one = |p: f32, a: f32, b: f32, da: f32, db: f32| {
        let (a, b, da, db) = if a <= b { (a, b, da, db) } else { (b, a, db, da) };
        if a == b {
            if da == db { da } else { 0.0 }
        } else if p <= a {
            da
        } else if p >= b {
            db
        } else {
            da + (p - a) / (b - a) * (db - da)
        }
    };
    for (k, &a) in known.iter().enumerate() {
        let b = known[(k + 1) % known.len()];
        let (da, db) = (delta[a].unwrap(), delta[b].unwrap());
        let mut i = (a + 1) % n;
        while i != b {
            delta[i] = Some((
                one(orig[i].x, orig[a].x, orig[b].x, da.0, db.0),
                one(orig[i].y, orig[a].y, orig[b].y, da.1, db.1),
            ));
            i = (i + 1) % n;
        }
    }
}
