//! Colours that run into each other.

use super::Ctx;
use super::parse::Node;
use super::value::{color, length, link, ratio, transform};
use crate::canvas::Color;
use crate::path::{Matrix, Path, Pt, pt};

/// What a gradient needs once its links are followed.
pub(super) struct Gradient {
    stops: Vec<(f32, [f32; 4])>,
    to_unit: Matrix,
    radial: Option<(f32, f32)>,
    spread: u8,
}

impl Gradient {
    pub(super) fn at(&self, x: f32, y: f32) -> u32 {
        let p = self.to_unit.apply(pt(x, y));
        let mut t = match self.radial {
            None => p.x,
            Some((fx, fy)) => {
                // Distance along the ray from the focus to the unit circle.
                let (dx, dy) = (p.x - fx, p.y - fy);
                let a = dx * dx + dy * dy;
                let b = fx * dx + fy * dy;
                let c = fx * fx + fy * fy - 1.0;
                let disc = (b * b - a * c).max(0.0).sqrt();
                if a < 1e-9 { 0.0 } else { a / (disc - b).max(1e-6) }
            }
        };
        t = match self.spread {
            1 => 1.0 - ((t.rem_euclid(2.0)) - 1.0).abs(),
            2 => t.rem_euclid(1.0),
            _ => t.clamp(0.0, 1.0),
        };
        let s = &self.stops;
        let i = s.iter().position(|s| s.0 >= t).unwrap_or(s.len() - 1);
        let c = if i == 0 || s[i].0 < t {
            s[i].1
        } else {
            let (a, b) = (&s[i - 1], &s[i]);
            let k = (t - a.0) / (b.0 - a.0).max(1e-6);
            std::array::from_fn(|j| a.1[j] + (b.1[j] - a.1[j]) * k)
        };
        Color::from_channels(c).premul()
    }
}

impl<'a> Ctx<'a> {
    pub(super) fn gradient(&self, g: &'a Node, path: &Path, m: &Matrix) -> Option<Gradient> {
        // Anything missing comes from the gradient this one refers to.
        let mut chain = vec![g];
        while let Some(n) = chain.last()?.get("href").and_then(|h| self.ids.get(link(h)).copied()) {
            if chain.len() > 8 {
                break;
            }
            chain.push(n);
        }
        let get = |k: &str| chain.iter().find_map(|n| n.get(k));
        let radial = match g.name.as_str() {
            "radialGradient" => true,
            "linearGradient" => false,
            _ => return None,
        };
        let mut stops = Vec::new();
        for s in chain.iter().find(|n| n.kids.iter().any(|k| k.name == "stop"))?.kids.iter().filter(|k| k.name == "stop") {
            let props = self.props(s);
            let last = |k: &str| props.iter().rev().find(|p| p.0 == k).map(|p| p.1.as_str());
            let current = last("color").and_then(color).unwrap_or(Color::BLACK);
            let c = match last("stop-color") {
                Some("currentColor") => current,
                Some(v) => color(v).unwrap_or(Color::BLACK),
                None => Color::BLACK,
            };
            let mut ch = c.channels();
            ch[3] *= last("stop-opacity").map_or(1.0, ratio);
            let at = last("offset").map_or(0.0, ratio).clamp(0.0, 1.0);
            stops.push((stops.last().map_or(at, |l: &(f32, _)| l.0.max(at)), ch));
        }
        let boxed = get("gradientUnits") != Some("userSpaceOnUse");
        let whole = if boxed { (1.0, 1.0) } else { self.view };
        let val = |k: &str, def: &str, w: f32| {
            let v = get(k).unwrap_or(def);
            length(v, w)
        };
        let mut space = *m;
        if boxed {
            let pts: Vec<Pt> = path.flatten(&Matrix::IDENTITY).into_iter().flat_map(|p| p.pts).collect();
            let f = |f: fn(f32, f32) -> f32, i: f32, a: fn(&Pt) -> f32| pts.iter().map(a).fold(i, f);
            let (x0, x1) = (f(f32::min, f32::MAX, |p| p.x), f(f32::max, f32::MIN, |p| p.x));
            let (y0, y1) = (f(f32::min, f32::MAX, |p| p.y), f(f32::max, f32::MIN, |p| p.y));
            if x1 <= x0 || y1 <= y0 {
                return None;
            }
            space = space.then(&Matrix([x1 - x0, 0.0, 0.0, y1 - y0, x0, y0]));
        }
        if let Some(t) = get("gradientTransform") {
            space = space.then(&transform(t));
        }
        let (unit, focus) = if radial {
            let (cx, cy, r) = (val("cx", "50%", whole.0), val("cy", "50%", whole.1), val("r", "50%", whole.0));
            if r <= 0.0 {
                return None;
            }
            let (mut fx, mut fy) = (get("fx").map_or(0.0, |v| (length(v, whole.0) - cx) / r), get("fy").map_or(0.0, |v| (length(v, whole.1) - cy) / r));
            let l = fx.hypot(fy);
            if l > 0.99 {
                fx *= 0.99 / l;
                fy *= 0.99 / l;
            }
            (Matrix([r, 0.0, 0.0, r, cx, cy]), Some((fx, fy)))
        } else {
            let (x1, y1) = (val("x1", "0", whole.0), val("y1", "0", whole.1));
            let (x2, y2) = (val("x2", "100%", whole.0), val("y2", "0", whole.1));
            let (dx, dy) = (x2 - x1, y2 - y1);
            if dx == 0.0 && dy == 0.0 {
                return None;
            }
            (Matrix([dx, dy, -dy, dx, x1, y1]), None)
        };
        Some(Gradient {
            stops,
            to_unit: space.then(&unit).invert()?,
            radial: focus,
            spread: match get("spreadMethod") {
                Some("reflect") => 1,
                Some("repeat") => 2,
                _ => 0,
            },
        })
    }
}
