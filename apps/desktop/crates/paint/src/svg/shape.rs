//! The outlines of the basic shapes, and dashes along them.

use super::Ctx;
use super::parse::Node;
use super::value::{length, numbers};
use crate::path::{Path, Poly, Seg, pt};

impl Ctx<'_> {
    pub(super) fn shape(&self, n: &Node) -> Option<Path> {
        let (w, h) = self.view;
        let v = |k: &str, whole: f32| n.num(k, whole);
        Some(match n.name.as_str() {
            "path" => Path::parse(n.get("d")?),
            "rect" => {
                let (rx, ry) = (n.get("rx").map(|x| length(x, w)), n.get("ry").map(|x| length(x, h)));
                let (rx, ry) = (rx.or(ry).unwrap_or(0.0), ry.or(rx).unwrap_or(0.0));
                let (rw, rh) = (v("width", w), v("height", h));
                if rw <= 0.0 || rh <= 0.0 {
                    return None;
                }
                Path::rect(v("x", w), v("y", h), rw, rh, rx, ry)
            }
            "circle" => Path::ellipse(v("cx", w), v("cy", h), v("r", w), v("r", w)),
            "ellipse" => Path::ellipse(v("cx", w), v("cy", h), v("rx", w), v("ry", h)),
            "line" => Path(vec![Seg::Move(pt(v("x1", w), v("y1", h))), Seg::Line(pt(v("x2", w), v("y2", h)))]),
            "polyline" | "polygon" => {
                let p = numbers(n.get("points")?);
                let mut out = Path::default();
                for c in p.as_chunks::<2>().0 {
                    out.line(c[0], c[1]);
                }
                if n.name == "polygon" {
                    out.0.push(Seg::Close);
                }
                out
            }
            _ => return None,
        })
    }
}

pub(super) fn dashed(polys: Vec<Poly>, dash: &[f32], offset: f32, k: f32) -> Vec<Poly> {
    let dash: Vec<f32> = dash.iter().map(|d| (d * k).max(0.01)).collect();
    let mut out = Vec::new();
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
