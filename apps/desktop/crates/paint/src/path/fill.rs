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

/// Coverage of a shape: exact along each scan line, with 16 lines per pixel
/// for small shapes and fewer for large ones.
pub fn rasterize(polys: &[Poly], even_odd: bool, w: usize, h: usize) -> Mask {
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
    let sub = if mh <= 64 { 16 } else if mh <= 256 { 8 } else { 5 };
    let fsub = sub as f32;
    let lines = mh * sub;
    // Crossings of every scan line, found by counting first so that they all
    // fit in one allocation.
    let mut counts = vec![0u32; lines + 1];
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
            edges.push((t.x - bx as f32, (t.y - by as f32) * fsub, u.x - bx as f32, (u.y - by as f32) * fsub, dir));
        }
    }
    let span = |y0: f32, y1: f32| {
        let a = (y0 - 0.5).ceil().max(0.0) as usize;
        let b = ((y1 - 0.5).ceil().max(0.0) as usize).min(lines);
        (a.min(b), b)
    };
    for e in &edges {
        let (a, b) = span(e.1, e.3);
        for c in &mut counts[a..b] {
            *c += 1;
        }
    }
    let mut total = 0;
    for c in &mut counts {
        let n = *c;
        *c = total;
        total += n;
    }
    let mut cross = vec![(0f32, 0i8); total as usize];
    let mut at = counts.clone();
    for e in &edges {
        let (a, b) = span(e.1, e.3);
        let k = (e.2 - e.0) / (e.3 - e.1);
        for y in a..b {
            cross[at[y] as usize] = (e.0 + (y as f32 + 0.5 - e.1) * k, e.4);
            at[y] += 1;
        }
    }
    let mut data = vec![0u8; mw * mh];
    let mut acc = vec![0f32; mw + 2];
    let fw = mw as f32;
    for row in 0..mh {
        acc.fill(0.0);
        let mut any = false;
        for y in row * sub..(row + 1) * sub {
            let c = &mut cross[counts[y] as usize..counts[y + 1] as usize];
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
        }
        if any {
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
