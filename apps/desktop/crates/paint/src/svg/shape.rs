//! The outlines of the basic shapes.

use super::Ctx;
use super::parse::Node;
use super::value::{length, numbers};
use crate::path::{Path, Seg, pt};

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
