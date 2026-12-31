//! The outlines of glyphs.

use super::Font;
use super::bytes::{f2dot14, i16_at, u16_at, u32_at};
use crate::path::{Path, Seg, pt};

/// How many points a glyph may have. Those built from others that are built
/// from others could have any number.
const MOST: usize = 1 << 18;

/// One outline point before curves are rebuilt.
#[derive(Clone, Copy, Default)]
pub(super) struct Point {
    pub(super) x: f32,
    pub(super) y: f32,
    on: bool,
}

impl Font {
    fn glyph_data(&self, g: u16) -> Option<&[u8]> {
        let (loca, glyf) = (self.table(b"loca")?, self.table(b"glyf")?);
        let d = &self.data[..];
        let g = g as usize;
        if g >= self.glyphs {
            return None;
        }
        let (a, b) = if self.long_loca {
            (u32_at(d, loca + g * 4), u32_at(d, loca + g * 4 + 4))
        } else {
            (u16_at(d, loca + g * 2) * 2, u16_at(d, loca + g * 2 + 2) * 2)
        };
        match b.cmp(&a) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => d.get(glyf + a..glyf + b),
            // They need not be in order: it ends by itself.
            std::cmp::Ordering::Less => d.get(glyf + a..),
        }
    }

    /// Lowest and highest point of a glyph.
    pub(super) fn extent(&self, g: u16) -> Option<(f32, f32)> {
        if let Some(o) = &self.post {
            let path = o.outline(g);
            let on = path.0.iter().filter_map(|s| match s {
                Seg::Move(p) | Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) => Some(p.y),
                Seg::Close => None,
            });
            return Some(on.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)))).filter(|e| e.0 <= e.1);
        }
        let (pts, _, _) = self.points(g)?;
        let on = pts.iter().flatten();
        Some(on.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y))))
    }

    /// Outline in font units, y upwards.
    pub fn outline(&self, g: u16) -> Path {
        if let Some(o) = &self.post {
            return o.outline(g);
        }
        let mut path = Path::default();
        let Some((contours, _, _)) = self.points(g) else { return path };
        for c in contours {
            let n = c.len();
            if n < 2 {
                continue;
            }
            let mid = |a: Point, b: Point| pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let first = c.iter().position(|p| p.on);
            let (start, from) = match first {
                Some(i) => (pt(c[i].x, c[i].y), i),
                None => (mid(c[n - 1], c[0]), n - 1),
            };
            path.0.push(Seg::Move(start));
            let mut ctrl: Option<Point> = None;
            for k in 1..=n {
                let p = c[(from + k) % n];
                if first.is_some() && k == n {
                    if let Some(q) = ctrl.take() {
                        path.0.push(Seg::Quad(pt(q.x, q.y), start));
                    }
                    break;
                }
                match (ctrl, p.on) {
                    (None, true) => path.0.push(Seg::Line(pt(p.x, p.y))),
                    (Some(q), true) => {
                        path.0.push(Seg::Quad(pt(q.x, q.y), pt(p.x, p.y)));
                        ctrl = None;
                    }
                    (None, false) => ctrl = Some(p),
                    (Some(q), false) => {
                        path.0.push(Seg::Quad(pt(q.x, q.y), mid(q, p)));
                        ctrl = Some(p);
                    }
                }
            }
            if let (None, Some(q)) = (first, ctrl) {
                path.0.push(Seg::Quad(pt(q.x, q.y), start));
            }
            path.0.push(Seg::Close);
        }
        path
    }

    /// Contours of a glyph with variations applied, its left shift, and how
    /// much the variation changes the advance.
    pub(super) fn points(&self, g: u16) -> Option<(Vec<Vec<Point>>, f32, f32)> {
        self.points_at(g, 0, &mut { MOST })
    }

    /// `left` is how much more there may be of it, with all it is built from.
    fn points_at(&self, g: u16, depth: usize, left: &mut usize) -> Option<(Vec<Vec<Point>>, f32, f32)> {
        let d = self.glyph_data(g)?;
        let contours = i16_at(d, 0);
        if contours >= 0.0 {
            let n = contours as usize;
            let ends: Vec<usize> = (0..n).map(|i| u16_at(d, 10 + i * 2)).collect();
            let total = ends.last().map_or(0, |e| e + 1);
            *left = left.checked_sub(1 + n + total)?;
            let mut i = 10 + n * 2;
            i += 2 + u16_at(d, i);
            let mut flags = Vec::with_capacity(total);
            while flags.len() < total {
                let f = *d.get(i)?;
                i += 1;
                flags.push(f);
                if f & 8 != 0 {
                    let r = *d.get(i)?;
                    i += 1;
                    flags.extend(std::iter::repeat_n(f, r as usize));
                }
            }
            flags.truncate(total);
            let mut axis = |short: u8, same: u8| -> Option<Vec<f32>> {
                let mut v = 0.0;
                flags
                    .iter()
                    .map(|f| {
                        if f & short != 0 {
                            let b = *d.get(i)? as f32;
                            i += 1;
                            v += if f & same != 0 { b } else { -b };
                        } else if f & same == 0 {
                            v += i16_at(d, i);
                            i += 2;
                        }
                        Some(v)
                    })
                    .collect()
            };
            let xs = axis(2, 16)?;
            let ys = axis(4, 32)?;
            let mut pts: Vec<Point> =
                (0..total).map(|k| Point { x: xs[k], y: ys[k], on: flags[k] & 1 != 0 }).collect();
            let (shift, wider) = if self.coords.is_empty() {
                (0.0, 0.0)
            } else {
                pts.extend([Point::default(); 4]);
                self.vary(g, &mut pts, &ends);
                let (a, b) = (pts[total].x, pts[total + 1].x);
                pts.truncate(total);
                (a, b - a)
            };
            let mut out = Vec::with_capacity(n);
            let mut s = 0;
            for e in ends {
                let c = pts.get(s..=e)?;
                out.push(c.iter().map(|p| Point { x: p.x - shift, ..*p }).collect());
                s = e + 1;
            }
            return Some((out, shift, wider));
        }
        if depth > 5 {
            return None;
        }
        // Built from other glyphs.
        let mut parts = Vec::new();
        let mut i = 10;
        loop {
            let (flags, child) = (u16_at(d, i), u16_at(d, i + 2) as u16);
            i += 4;
            let (mut dx, mut dy);
            if flags & 1 != 0 {
                (dx, dy) = (i16_at(d, i), i16_at(d, i + 2));
                i += 4;
            } else {
                (dx, dy) = (*d.get(i)? as i8 as f32, *d.get(i + 1)? as i8 as f32);
                i += 2;
            }
            if flags & 2 == 0 {
                (dx, dy) = (0.0, 0.0); // matched by point number, which UI fonts do not use
            }
            let mut m = [1.0, 0.0, 0.0, 1.0];
            if flags & 8 != 0 {
                m[0] = f2dot14(d, i);
                m[3] = m[0];
                i += 2;
            } else if flags & 0x40 != 0 {
                m[0] = f2dot14(d, i);
                m[3] = f2dot14(d, i + 2);
                i += 4;
            } else if flags & 0x80 != 0 {
                m = std::array::from_fn(|k| f2dot14(d, i + k * 2));
                i += 8;
            }
            *left = left.checked_sub(1)?;
            parts.push((child, Point { x: dx, y: dy, on: true }, m));
            if flags & 0x20 == 0 {
                break;
            }
        }
        let (mut shift, mut wider) = (0.0, 0.0);
        if !self.coords.is_empty() {
            let n = parts.len();
            let mut pts: Vec<Point> = parts.iter().map(|p| p.1).collect();
            pts.extend([Point::default(); 4]);
            self.vary(g, &mut pts, &[]);
            for (p, q) in parts.iter_mut().zip(&pts) {
                p.1 = *q;
            }
            shift = pts[n].x;
            wider = pts[n + 1].x - shift;
        }
        let mut out = Vec::new();
        for (child, o, m) in parts {
            let Some((cs, _, _)) = self.points_at(child, depth + 1, left) else { continue };
            for c in cs {
                out.push(
                    c.iter()
                        .map(|p| Point {
                            x: m[0] * p.x + m[2] * p.y + o.x - shift,
                            y: m[1] * p.x + m[3] * p.y + o.y,
                            on: p.on,
                        })
                        .collect(),
                );
            }
        }
        Some((out, shift, wider))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_built_of_itself_comes_to_an_end() {
        // Five hundred times itself, and each of those again.
        let mut glyf = vec![0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0];
        for i in 0..500 {
            glyf.extend([0, if i < 499 { 0x22 } else { 2 }, 0, 0, 0, 0]);
        }
        let mut head = vec![0; 54];
        head[51] = 1;
        let loca = [0u32, glyf.len() as u32].map(u32::to_be_bytes).concat();
        let maxp = vec![0, 1, 0, 0, 0, 1];
        let all = [(b"glyf", glyf), (b"head", head), (b"loca", loca), (b"maxp", maxp)];
        let mut d = vec![0, 1, 0, 0, 0, all.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut at = d.len() + all.len() * 16;
        for (name, t) in &all {
            d.extend(name.iter().copied().chain([0; 4]).chain((at as u32).to_be_bytes()).chain((t.len() as u32).to_be_bytes()));
            at += t.len();
        }
        all.iter().for_each(|t| d.extend(&t.1));
        let f = Font::bare(d).unwrap();
        let mut left = MOST;
        assert!(f.points_at(0, 0, &mut left).is_some() && left == 0);
        assert!(f.outline(0).0.is_empty());
    }
}
