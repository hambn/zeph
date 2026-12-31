//! How much of each pixel a shape covers.

use super::Poly;

/// Coverage, placed in device pixels.
#[derive(Clone, Default)]
pub struct Mask {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

/// So many crossings are kept at once, and one shape has no more than so many.
const ONCE: usize = 1 << 20;
const MOST: u64 = 1 << 25;

/// Coverage of a shape: exact along each scan line, with 16 lines per pixel
/// for small shapes and fewer for large ones.
pub fn rasterize(polys: &[Poly], even_odd: bool, w: usize, h: usize) -> Mask {
    fill(polys, even_odd, w, h, ONCE)
}

fn fill(polys: &[Poly], even_odd: bool, w: usize, h: usize, once: usize) -> Mask {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in polys.iter().flat_map(|p| &p.pts) {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let bx = x0.floor().max(0.0) as i32;
    let by = y0.floor().max(0.0) as i32;
    let ex = x1.ceil().min(w as f32) as i32;
    let ey = y1.ceil().min(h as f32) as i32;
    if ex <= bx || ey <= by || !(x1 - x0).is_finite() {
        return Mask::default();
    }
    let (mw, mh) = ((ex - bx) as usize, (ey - by) as usize);
    let mut edges: Vec<(f32, f32, f32, f32, i8)> = Vec::new();
    for p in polys {
        let n = p.pts.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            if a.y == b.y {
                continue;
            }
            let (t, u, dir) = if a.y < b.y { (a, b, 1i8) } else { (b, a, -1) };
            edges.push((t.x - bx as f32, t.y - by as f32, u.x - bx as f32, u.y - by as f32, dir));
        }
    }
    let span = |e: &(f32, f32, f32, f32, i8), lines: usize| {
        let a = (e.1 - 0.5).ceil().max(0.0) as usize;
        let b = ((e.3 - 0.5).ceil().max(0.0) as usize).min(lines);
        (a.min(b), b)
    };
    // How many edges each scan line crosses: more where one begins, and less
    // where it ends.
    let count = |sub: usize| {
        let (lines, k) = (mh * sub, sub as f32);
        let mut counts = vec![0u32; lines + 1];
        for e in &edges {
            let (a, b) = span(&(e.0, e.1 * k, e.2, e.3 * k, e.4), lines);
            counts[a] = counts[a].wrapping_add(1);
            counts[b] = counts[b].wrapping_sub(1);
        }
        let mut now = 0u32;
        counts.iter_mut().for_each(|c| {
            now = now.wrapping_add(*c);
            *c = now;
        });
        let all: u64 = counts.iter().map(|c| *c as u64).sum();
        (counts, all)
    };
    let mut sub = if mh <= 64 {
        16
    } else if mh <= 256 {
        8
    } else {
        5
    };
    let (mut counts, mut all) = count(sub);
    if all > MOST {
        sub = 1;
        (counts, all) = count(sub);
        if all > MOST {
            return Mask::default();
        }
    }
    let fsub = sub as f32;
    let lines = mh * sub;
    for e in &mut edges {
        (e.1, e.3) = (e.1 * fsub, e.3 * fsub);
    }
    // The crossings, for as many scan lines at a time as fit.
    let mut cross: Vec<(f32, i8)> = Vec::new();
    let mut first: Vec<usize> = Vec::new();
    let mut at: Vec<usize> = Vec::new();
    let (mut from, mut to) = (0, 0);
    let mut data = vec![0u8; mw * mh];
    let mut acc = vec![0f32; mw + 2];
    let fw = mw as f32;
    let mut any = false;
    for y in 0..lines {
        if y == to {
            from = to;
            first.clear();
            first.push(0);
            let mut n = 0;
            while to < lines && (to == from || n + counts[to] as usize <= once) {
                n += counts[to] as usize;
                first.push(n);
                to += 1;
            }
            cross.clear();
            cross.resize(n, (0.0, 0));
            at.clone_from(&first);
            for e in &edges {
                let (a, b) = span(e, lines);
                let k = (e.2 - e.0) / (e.3 - e.1);
                for y in a.max(from)..b.min(to) {
                    cross[at[y - from]] = (e.0 + (y as f32 + 0.5 - e.1) * k, e.4);
                    at[y - from] += 1;
                }
            }
        }
        let row = y / sub;
        if y % sub == 0 {
            acc.fill(0.0);
            any = false;
        }
        let c = &mut cross[first[y - from]..first[y - from + 1]];
        c.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut wind = 0i32;
        for i in 0..c.len().saturating_sub(1) {
            wind += if even_odd { 1 } else { c[i].1 as i32 };
            if if even_odd { wind & 1 == 0 } else { wind == 0 } {
                continue;
            }
            let (a, b) = (c[i].0.clamp(0.0, fw), c[i + 1].0.clamp(0.0, fw));
            if b <= a {
                continue;
            }
            any = true;
            let (ia, ib) = (a as usize, b as usize);
            if ia == ib {
                acc[ia] += b - a;
                acc[ia + 1] -= b - a;
            } else {
                let fa = a - ia as f32;
                let fb = b - ib as f32;
                acc[ia] += 1.0 - fa;
                acc[ia + 1] += fa;
                acc[ib] += fb - 1.0;
                acc[ib + 1] -= fb;
            }
        }
        if any && y % sub == sub - 1 {
            let k = 255.0 / fsub;
            let mut sum = 0.0;
            for (o, a) in data[row * mw..].iter_mut().zip(&acc).take(mw) {
                sum += a;
                *o = (sum * k + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }
    Mask { x: bx, y: by, w: mw, h: mh, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::pt;

    fn star(n: usize, size: f32) -> Vec<Poly> {
        let mut r = 7u32;
        let mut next = || {
            r = r.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (r >> 16) as f32 / 65536.0 * size * 1.2 - size * 0.1
        };
        vec![Poly { pts: (0..n).map(|_| pt(next(), next())).collect(), closed: true }]
    }

    #[test]
    fn a_few_lines_at_a_time_are_the_same_as_all() {
        for (n, size) in [(3, 20.0), (40, 60.0), (90, 200.0), (60, 400.0)] {
            for even_odd in [false, true] {
                let (p, s) = (star(n, size), size as usize);
                let all = fill(&p, even_odd, s, s, ONCE);
                assert!(all.data.iter().any(|d| *d > 0));
                for once in [1, 500] {
                    assert!(fill(&p, even_odd, s, s, once).data == all.data, "{n} {size} {once}");
                }
            }
        }
    }

    #[test]
    fn too_much_to_fill_is_left_out() {
        // Up and down so often that it crosses each line far too many times.
        let pts = (0..200_000).map(|i| pt((i % 997) as f32, if i % 2 == 0 { 0.0 } else { 1000.0 })).collect();
        assert!(rasterize(&[Poly { pts, closed: true }], false, 1000, 1000).data.is_empty());
    }
}
