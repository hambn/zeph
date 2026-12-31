//! Outlines, strokes, and turning them into coverage.

mod fill;
mod read;
mod stroke;
pub use fill::{Mask, rasterize};
pub use read::number;
pub use stroke::{Stroke, dashed, outline};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

/// x' = a·x + c·y + e, y' = b·x + d·y + f
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f32; 6]);
impl Matrix {
    pub const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pub fn scale(x: f32, y: f32) -> Matrix {
        Matrix([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    pub fn translate(x: f32, y: f32) -> Matrix {
        Matrix([1.0, 0.0, 0.0, 1.0, x, y])
    }

    /// Apply `o` first, then self.
    pub fn then(&self, o: &Matrix) -> Matrix {
        let (m, n) = (&self.0, &o.0);
        Matrix([
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            m[0] * n[4] + m[2] * n[5] + m[4],
            m[1] * n[4] + m[3] * n[5] + m[5],
        ])
    }

    pub fn apply(&self, p: Pt) -> Pt {
        let m = &self.0;
        pt(m[0] * p.x + m[2] * p.y + m[4], m[1] * p.x + m[3] * p.y + m[5])
    }

    pub fn invert(&self) -> Option<Matrix> {
        let m = &self.0;
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-12 {
            return None;
        }
        let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
        Some(Matrix([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])]))
    }

    /// How much the matrix enlarges things on average.
    pub fn size(&self) -> f32 {
        let m = &self.0;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Seg {
    Move(Pt),
    Line(Pt),
    Quad(Pt, Pt),
    Cubic(Pt, Pt, Pt),
    Close,
}

#[derive(Clone, Debug, Default)]
pub struct Path(pub Vec<Seg>);

/// Points of one outline, and whether it returns to its start.
pub struct Poly {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

impl Path {
    pub fn line(&mut self, x: f32, y: f32) {
        self.0.push(if self.0.is_empty() { Seg::Move(pt(x, y)) } else { Seg::Line(pt(x, y)) });
    }

    pub fn rect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Path {
        let (rx, ry) = (rx.min(w / 2.0).max(0.0), ry.min(h / 2.0).max(0.0));
        if rx <= 0.0 || ry <= 0.0 {
            return Path(vec![Seg::Move(pt(x, y)), Seg::Line(pt(x + w, y)), Seg::Line(pt(x + w, y + h)), Seg::Line(pt(x, y + h)), Seg::Close]);
        }
        let k = 0.447_715; // 1 - the circle constant for cubics
        let (kx, ky) = (rx * k, ry * k);
        let (r, b) = (x + w, y + h);
        Path(vec![
            Seg::Move(pt(x + rx, y)),
            Seg::Line(pt(r - rx, y)),
            Seg::Cubic(pt(r - kx, y), pt(r, y + ky), pt(r, y + ry)),
            Seg::Line(pt(r, b - ry)),
            Seg::Cubic(pt(r, b - ky), pt(r - kx, b), pt(r - rx, b)),
            Seg::Line(pt(x + rx, b)),
            Seg::Cubic(pt(x + kx, b), pt(x, b - ky), pt(x, b - ry)),
            Seg::Line(pt(x, y + ry)),
            Seg::Cubic(pt(x, y + ky), pt(x + kx, y), pt(x + rx, y)),
            Seg::Close,
        ])
    }

    pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
        Path::rect(cx - rx, cy - ry, rx * 2.0, ry * 2.0, rx, ry)
    }

    /// Straight pieces only, in device space.
    pub fn flatten(&self, m: &Matrix) -> Vec<Poly> {
        let mut out: Vec<Poly> = Vec::new();
        let mut pts: Vec<Pt> = Vec::new();
        let mut cur = pt(0.0, 0.0);
        let mut start = cur;
        // An endless one gets by with fewer points.
        let most = ((1 << 21) as f32 / self.0.len().max(1) as f32).max(1.0);
        let done = |pts: &mut Vec<Pt>, closed: bool, out: &mut Vec<Poly>| {
            if !pts.is_empty() {
                out.push(Poly { pts: std::mem::take(pts), closed });
            }
        };
        for s in &self.0 {
            if pts.is_empty() && !matches!(s, Seg::Move(_) | Seg::Close) {
                pts.push(cur);
            }
            match *s {
                Seg::Move(p) => {
                    done(&mut pts, false, &mut out);
                    cur = m.apply(p);
                    start = cur;
                    pts.push(cur);
                }
                Seg::Line(p) => {
                    cur = m.apply(p);
                    pts.push(cur);
                }
                Seg::Quad(c, e) => {
                    let (c, e) = (m.apply(c), m.apply(e));
                    let dev = (cur.x - 2.0 * c.x + e.x).hypot(cur.y - 2.0 * c.y + e.y);
                    let n = (dev * 1.6).sqrt().ceil().clamp(1.0, most.min(64.0)) as usize;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        let u = 1.0 - t;
                        pts.push(pt(
                            u * u * cur.x + 2.0 * u * t * c.x + t * t * e.x,
                            u * u * cur.y + 2.0 * u * t * c.y + t * t * e.y,
                        ));
                    }
                    cur = e;
                }
                Seg::Cubic(a, b, e) => {
                    let (a, b, e) = (m.apply(a), m.apply(b), m.apply(e));
                    let d1 = (cur.x - 2.0 * a.x + b.x).hypot(cur.y - 2.0 * a.y + b.y);
                    let d2 = (a.x - 2.0 * b.x + e.x).hypot(a.y - 2.0 * b.y + e.y);
                    let n = (d1.max(d2) * 4.0).sqrt().ceil().clamp(1.0, most.min(96.0)) as usize;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        let u = 1.0 - t;
                        let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        pts.push(pt(
                            w0 * cur.x + w1 * a.x + w2 * b.x + w3 * e.x,
                            w0 * cur.y + w1 * a.y + w2 * b.y + w3 * e.y,
                        ));
                    }
                    cur = e;
                }
                Seg::Close => {
                    done(&mut pts, true, &mut out);
                    cur = start;
                }
            }
        }
        done(&mut pts, false, &mut out);
        out
    }

    pub fn fill(&self, m: &Matrix, even_odd: bool, w: usize, h: usize) -> Mask {
        rasterize(&self.flatten(m), even_odd, w, h)
    }

    pub fn stroke(&self, m: &Matrix, width: f32, style: Stroke, w: usize, h: usize) -> Mask {
        rasterize(&outline(&self.flatten(m), width * m.size(), style), false, w, h)
    }
}

