//! Colours that change from one place to another.

use crate::With;
use crate::color::Space;
use crate::func::Func;
use crate::layer::{Area, Layer};
use engine::files::pdf::{Dict, File, Obj};
use paint::path::{Matrix, Pt, pt};
use std::rc::Rc;

enum Kind {
    /// Its own function of both ways, and the bounds for it.
    Own(Func, Rc<Space>, [f32; 4]),
    Line([f32; 4]),
    Rings([f32; 6]),
    /// Drawn beforehand.
    Mesh(Layer),
}

pub struct Shade {
    kind: Kind,
    /// From the picture back to where the numbers are meant.
    back: Matrix,
    /// The colours from the beginning to the end.
    table: Vec<u32>,
    on: [bool; 2],
    ground: Option<u32>,
    bounds: Option<[f32; 4]>,
    /// From there to the numbers of its own function.
    own: Matrix,
}

const STEPS: usize = 256;

/// One corner of a triangle.
#[derive(Clone, Copy, Default)]
struct Corner {
    p: Pt,
    c: [f32; 3],
}

impl Shade {
    /// `m` leads to the picture, of which only an area is seen.
    pub fn read(f: &File, o: Option<&Obj>, with: &With, m: &Matrix, area: &Area, over: &dyn Fn() -> bool) -> Option<Shade> {
        let (d, id) = match (f.real(o)?, o?) {
            (Obj::Dict(d), Obj::Ref(id)) => (d, Some(*id)),
            (Obj::Dict(d), _) => (d, None),
            _ => return None,
        };
        let space = with.space(f, d.get("ColorSpace"))?;
        let how = d.get("Function").and_then(|o| Func::read(f, Some(o)));
        let four = |k: &str| f.numbers(d.get(k)).and_then(|v| <[f32; 4]>::try_from(v).ok());
        let kind = f.number(d.get("ShadingType"))? as i32;
        let ends = f.numbers(d.get("Domain")).filter(|v| v.len() >= 2).unwrap_or(vec![0.0, 1.0]);
        let decode = f.numbers(d.get("Decode")).unwrap_or_default();
        // For meshes the bounds are those of the numbers in them.
        let (t0, t1) = if kind > 3 { (*decode.get(4).unwrap_or(&0.0), *decode.get(5).unwrap_or(&1.0)) } else { (ends[0], ends[1]) };
        let mut out = Vec::new();
        let table = match &how {
            Some(h) if kind > 1 => (0..STEPS)
                .map(|i| {
                    h.eval(&[t0 + (t1 - t0) * i as f32 / (STEPS - 1) as f32], &mut out);
                    space.color(&out)
                })
                .collect(),
            _ => Vec::new(),
        };
        let (back, mut own) = (m.invert()?, Matrix::IDENTITY);
        let kind = match kind {
            1 => {
                own = f.numbers(d.get("Matrix")).and_then(|v| v.try_into().ok()).map_or(Matrix::IDENTITY, Matrix).invert()?;
                Kind::Own(how?, space, four("Domain").unwrap_or([0.0, 1.0, 0.0, 1.0]))
            }
            2 if !table.is_empty() => Kind::Line(four("Coords")?),
            3 if !table.is_empty() => Kind::Rings(f.numbers(d.get("Coords"))?.try_into().ok()?),
            4..=7 => {
                let data = f.stream(id?)?.1;
                Kind::Mesh(mesh(f, &d, kind, &data, &decode, &space, how.is_some().then_some(&table), m, area, over)?)
            }
            _ => return None,
        };
        let on = f.list(d.get("Extend")).map_or([false; 2], |v| [0, 1].map(|i| v.get(i) == Some(&Obj::Word("true".into()))));
        let ground = f.numbers(d.get("Background")).map(|v| with.space(f, d.get("ColorSpace")).map_or(0, |s| s.color(&v)));
        Some(Shade { kind, back, table, on, ground, bounds: four("BBox"), own })
    }

    /// Without what is behind it: the operator that paints it leaves it out.
    pub fn bare(mut self) -> Shade {
        self.ground = None;
        self
    }

    fn at(&self, t: f32) -> u32 {
        self.table[(t.clamp(0.0, 1.0) * (STEPS - 1) as f32 + 0.5) as usize]
    }

    pub fn color(&self, x: i32, y: i32) -> u32 {
        let none = self.ground.unwrap_or(0);
        let p = self.back.apply(pt(x as f32 + 0.5, y as f32 + 0.5));
        if self.bounds.is_some_and(|b| p.x < b[0].min(b[2]) || p.x > b[0].max(b[2]) || p.y < b[1].min(b[3]) || p.y > b[1].max(b[3])) {
            return 0;
        }
        // Past an end it goes on as it was there, or not at all.
        let along = |t: f32| if (t < 0.0 && !self.on[0]) || (t > 1.0 && !self.on[1]) { none } else { self.at(t) };
        match &self.kind {
            Kind::Own(how, space, d) => {
                let p = self.own.apply(p);
                if p.x < d[0] || p.x > d[1] || p.y < d[2] || p.y > d[3] {
                    return none;
                }
                let mut out = Vec::with_capacity(4);
                how.eval(&[p.x, p.y], &mut out);
                space.color(&out)
            }
            Kind::Line([x0, y0, x1, y1]) => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let l = dx * dx + dy * dy;
                if l == 0.0 {
                    return none;
                }
                along(((p.x - x0) * dx + (p.y - y0) * dy) / l)
            }
            Kind::Rings([x0, y0, r0, x1, y1, r1]) => {
                // The largest ring through this place.
                let (cx, cy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                let (px, py) = (p.x - x0, p.y - y0);
                let a = cx * cx + cy * cy - dr * dr;
                let b = px * cx + py * cy + r0 * dr;
                let c = px * px + py * py - r0 * r0;
                let fits = |t: f32| (r0 + t * dr >= 0.0 && (t >= 0.0 || self.on[0]) && (t <= 1.0 || self.on[1])).then_some(t);
                let t = if a.abs() < 1e-6 {
                    if b == 0.0 { None } else { fits(c / (2.0 * b)) }
                } else {
                    let q = b * b - a * c;
                    if q < 0.0 {
                        None
                    } else {
                        let (one, two) = ((b + q.sqrt()) / a, (b - q.sqrt()) / a);
                        fits(one.max(two)).or_else(|| fits(one.min(two)))
                    }
                };
                t.map_or(none, |t| self.at(t))
            }
            Kind::Mesh(l) => {
                let c = l.get(x, y);
                if c == 0 { none } else { c }
            }
        }
    }
}

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, n: usize) -> Option<f64> {
        if self.at + n > self.b.len() * 8 {
            return None;
        }
        let mut v = 0u64;
        for _ in 0..n {
            v = v << 1 | (self.b[self.at / 8] >> (7 - self.at % 8) & 1) as u64;
            self.at += 1;
        }
        Some(v as f64)
    }

    fn part(&mut self, n: usize, lo: f32, hi: f32) -> Option<f32> {
        let most = ((1u64 << n) - 1).max(1) as f64;
        Some(lo + (self.take(n)? / most) as f32 * (hi - lo))
    }

    fn end(&mut self) {
        self.at = self.at.next_multiple_of(8);
    }
}

#[allow(clippy::too_many_arguments)]
fn mesh(
    f: &File,
    d: &Dict,
    kind: i32,
    data: &[u8],
    decode: &[f32],
    space: &Space,
    table: Option<&Vec<u32>>,
    m: &Matrix,
    area: &Area,
    over: &dyn Fn() -> bool,
) -> Option<Layer> {
    let whole = |k: &str| f.number(d.get(k)).map(|n| (n as usize).clamp(1, 32));
    let (place, part) = (whole("BitsPerCoordinate")?, whole("BitsPerComponent")?);
    let flag = whole("BitsPerFlag").unwrap_or(8);
    let n = if table.is_some() { 1 } else { space.n() };
    if decode.len() < 4 + n * 2 {
        return None;
    }
    let mut out = Layer::new(area, 0)?;
    let mut b = Bits { b: data, at: 0 };
    let point = |b: &mut Bits| Some(m.apply(pt(b.part(place, decode[0], decode[1])?, b.part(place, decode[2], decode[3])?)));
    let color = |b: &mut Bits| {
        if table.is_some() {
            return Some([b.part(part, 0.0, 1.0)?, 0.0, 0.0]);
        }
        let v: Option<Vec<f32>> = (0..n).map(|i| b.part(part, decode[4 + i * 2], decode[5 + i * 2])).collect();
        let c = space.color(&v?);
        Some([(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32])
    };
    let table = table.map(|t| &t[..]);
    match kind {
        4 => {
            let mut v: Vec<Corner> = Vec::new();
            while let Some(k) = b.take(flag) {
                let Some(c) = point(&mut b).and_then(|p| Some(Corner { p, c: color(&mut b)? })) else { break };
                b.end();
                if over() {
                    break;
                }
                match (k as u32 & 3, v.len()) {
                    (1, 3) => {
                        v.remove(0);
                    }
                    (2, 3) => {
                        v.remove(1);
                    }
                    (_, 3) => v.clear(),
                    _ => {}
                }
                v.push(c);
                if let [a, b, c] = v[..] {
                    triangle(&mut out, [a, b, c], table);
                }
            }
        }
        5 => {
            let per = f.number(d.get("VerticesPerRow"))?.clamp(2.0, 65536.0) as usize;
            let mut above: Vec<Corner> = Vec::new();
            loop {
                let row: Option<Vec<Corner>> = (0..per)
                    .map(|_| {
                        let c = Corner { p: point(&mut b)?, c: color(&mut b)? };
                        b.end();
                        Some(c)
                    })
                    .collect();
                let Some(row) = row else { break };
                for (a, b) in above.windows(2).zip(row.windows(2)) {
                    if over() {
                        return Some(out);
                    }
                    triangle(&mut out, [a[0], a[1], b[0]], table);
                    triangle(&mut out, [a[1], b[1], b[0]], table);
                }
                above = row;
            }
        }
        _ => {
            // Twelve points around it, and perhaps four more within.
            let (mut p, mut c) = ([Pt::default(); 16], [[0f32; 3]; 4]);
            let mut any = false;
            while let Some(k) = b.take(flag) {
                let k = k as usize & 3;
                let k = if any { k } else { 0 };
                let (mut from, mut had) = (0, 0);
                if k > 0 {
                    let (op, oc) = (p, c);
                    (0..4).for_each(|i| p[i] = op[(k * 3 + i) % 12]);
                    (c[0], c[1]) = (oc[k], oc[(k + 1) % 4]);
                    (from, had) = (4, 2);
                }
                let mut read = || {
                    for p in p.iter_mut().take(if kind == 7 { 16 } else { 12 }).skip(from) {
                        *p = point(&mut b)?;
                    }
                    c.iter_mut().skip(had).try_for_each(|c| {
                        *c = color(&mut b)?;
                        Some(())
                    })
                };
                if read().is_none() || over() {
                    break;
                }
                b.end();
                any = true;
                if kind == 6 {
                    within(&mut p);
                }
                patch(&mut out, &p, &c, table);
            }
        }
    }
    Some(out)
}

/// The points within a patch that has only those around it.
fn within(p: &mut [Pt; 16]) {
    let mix = |v: [(f32, usize); 8]| {
        let (mut x, mut y) = (0.0, 0.0);
        for (k, i) in v {
            x += p[i].x * k / 9.0;
            y += p[i].y * k / 9.0;
        }
        pt(x, y)
    };
    // Around it go: 0 1 2 3 up, 4 5 6 along the top, 7 8 9 down, 10 11 back.
    let v = [
        mix([(-4.0, 0), (6.0, 1), (6.0, 11), (-2.0, 3), (-2.0, 9), (3.0, 4), (3.0, 8), (-1.0, 6)]),
        mix([(-4.0, 3), (6.0, 2), (6.0, 4), (-2.0, 0), (-2.0, 6), (3.0, 11), (3.0, 7), (-1.0, 9)]),
        mix([(-4.0, 6), (6.0, 7), (6.0, 5), (-2.0, 9), (-2.0, 3), (3.0, 10), (3.0, 2), (-1.0, 0)]),
        mix([(-4.0, 9), (6.0, 8), (6.0, 10), (-2.0, 6), (-2.0, 0), (3.0, 1), (3.0, 5), (-1.0, 3)]),
    ];
    p[12..].copy_from_slice(&v);
}

fn patch(out: &mut Layer, p: &[Pt; 16], c: &[[f32; 3]; 4], table: Option<&[u32]>) {
    // By rows from the first side to the opposite one.
    const AT: [[usize; 4]; 4] = [[0, 1, 2, 3], [11, 12, 13, 4], [10, 15, 14, 5], [9, 8, 7, 6]];
    let (mut lo, mut hi) = (p[0], p[0]);
    for q in p {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(q.x), lo.y.min(q.y), hi.x.max(q.x), hi.y.max(q.y));
    }
    let a = out.area();
    if hi.x < a.x0 as f32 || hi.y < a.y0 as f32 || lo.x > a.x1 as f32 || lo.y > a.y1 as f32 {
        return;
    }
    let n = (((hi.x - lo.x).max(hi.y - lo.y) / 6.0).ceil()).clamp(2.0, 24.0) as usize;
    let weigh = |t: f32| {
        let u = 1.0 - t;
        [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]
    };
    let corner = |i: usize, j: usize| {
        let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
        let (wu, wv) = (weigh(u), weigh(v));
        let mut o = Corner::default();
        for (r, wu) in AT.iter().zip(wu) {
            for (k, wv) in r.iter().zip(wv) {
                o.p.x += p[*k].x * wu * wv;
                o.p.y += p[*k].y * wu * wv;
            }
        }
        o.c = std::array::from_fn(|k| (1.0 - u) * ((1.0 - v) * c[0][k] + v * c[1][k]) + u * ((1.0 - v) * c[3][k] + v * c[2][k]));
        o
    };
    let mut above: Vec<Corner> = (0..=n).map(|j| corner(0, j)).collect();
    for i in 1..=n {
        let row: Vec<Corner> = (0..=n).map(|j| corner(i, j)).collect();
        for (a, b) in above.windows(2).zip(row.windows(2)) {
            triangle(out, [a[0], a[1], b[0]], table);
            triangle(out, [a[1], b[1], b[0]], table);
        }
        above = row;
    }
}

fn triangle(out: &mut Layer, v: [Corner; 3], table: Option<&[u32]>) {
    let [a, b, c] = v;
    let all = (b.p.x - a.p.x) * (c.p.y - a.p.y) - (c.p.x - a.p.x) * (b.p.y - a.p.y);
    if all == 0.0 || !all.is_finite() {
        return;
    }
    let area = out.area();
    let lo = |f: fn(&Corner) -> f32, n: i32| (v.iter().map(f).fold(f32::MAX, f32::min) - 0.5).floor().max(n as f32) as i32;
    let hi = |f: fn(&Corner) -> f32, n: i32| ((v.iter().map(f).fold(f32::MIN, f32::max) + 0.5).ceil().min(n as f32)) as i32;
    let (x0, x1, y0, y1) = (lo(|c| c.p.x, area.x0), hi(|c| c.p.x, area.x1), lo(|c| c.p.y, area.y0), hi(|c| c.p.y, area.y1));
    // A little beyond its sides, so that no seam is left to the next one.
    let slack = -0.02;
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let wb = ((px - a.p.x) * (c.p.y - a.p.y) - (c.p.x - a.p.x) * (py - a.p.y)) / all;
            let wc = ((b.p.x - a.p.x) * (py - a.p.y) - (px - a.p.x) * (b.p.y - a.p.y)) / all;
            let wa = 1.0 - wb - wc;
            if wa < slack || wb < slack || wc < slack {
                continue;
            }
            let m = |i: usize| a.c[i] * wa + b.c[i] * wb + c.c[i] * wc;
            let color = match table {
                Some(t) => t[(m(0).clamp(0.0, 1.0) * (t.len() - 1) as f32 + 0.5) as usize],
                None => {
                    let q = |i: usize| (m(i).clamp(0.0, 255.0) + 0.5) as u32;
                    0xff00_0000 | q(0) << 16 | q(1) << 8 | q(2)
                }
            };
            out.row(y, x, x + 1)[0] = color;
        }
    }
}
