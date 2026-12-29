//! Graphs: which curves a text asks for, and where they run.

use crate::maths::expr::{X, is_named, read};
use crate::maths::zeros;

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// y as a sum in x.
    Of(X),
    /// Wherever this is nought.
    Where(X),
    /// Distance from the middle at an angle.
    Around(X),
    /// Straight up at one x.
    At(f64),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Curve {
    pub label: String,
    pub kind: Kind,
}

/// The part of the plane that is seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub x: f64,
    pub y: f64,
    /// Half the width.
    pub reach: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Zero,
    Top,
    Bottom,
    Cross,
}

fn pieces(s: &str) -> Vec<&str> {
    let (mut v, mut deep, mut from) = (Vec::new(), 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' | '{' => deep += 1,
            ')' | ']' | '}' => deep -= 1,
            ',' | ';' | '\n' if deep <= 0 => {
                v.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    v.push(&s[from..]);
    v.into_iter().map(str::trim).filter(|p| !p.is_empty()).collect()
}

fn curve(s: &str) -> Option<Curve> {
    let low = s.to_lowercase();
    let only = |x: X, allow: &[char]| x.vars().iter().all(|v| allow.contains(v)).then_some(x);
    // One letter other than x stands for it.
    let of = |t: &str| -> Option<X> {
        let x = read(t)?;
        match x.vars()[..] {
            [] | ['x'] => Some(x),
            [c] if c != 'y' => Some(x.put(c, &X::Var('x'))),
            _ => None,
        }
    };
    if let Some((l, r)) = low.split_once('=') {
        let (l, r) = (l.trim(), r.trim());
        if matches!(l, "y" | "f(x)" | "g(x)" | "h(x)") {
            if let Some(x) = of(r) {
                return Some(Curve { label: format!("{l} = {}", x.write()), kind: Kind::Of(x) });
            }
        }
        if l == "r" || l == "r(θ)" {
            let x = read(r)?;
            let x = match x.vars()[..] {
                [] | ['θ'] => x,
                [c] => x.put(c, &X::Var('θ')),
                _ => return None,
            };
            return Some(Curve { label: format!("r = {}", x.write()), kind: Kind::Around(x) });
        }
        let (a, b) = (read(l)?, read(r)?);
        if l == "x" && b.vars().is_empty() {
            return Some(Curve { label: format!("x = {}", b.write()), kind: Kind::At(b.eval(&[])) });
        }
        let f = only(X::Sub(Box::new(a.clone()), Box::new(b.clone())), &['x', 'y'])?;
        if f.vars().is_empty() {
            return None;
        }
        // An equation in x alone is its left side, and where that meets the right.
        if !f.has('y') {
            return Some(Curve { label: format!("y = {}", f.simple().write()), kind: Kind::Of(f) });
        }
        return Some(Curve { label: format!("{} = {}", a.write(), b.write()), kind: Kind::Where(f) });
    }
    let x = of(&low)?;
    Some(Curve { label: format!("y = {}", x.write()), kind: Kind::Of(x) })
}

/// The curves a text describes, if every part of it is one.
pub fn read_all(text: &str) -> Option<Vec<Curve>> {
    let t = text.trim();
    let t = ["graph of ", "graph ", "plot ", "draw "].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t);
    let v: Vec<Curve> = pieces(t).into_iter().map(curve).collect::<Option<_>>()?;
    (!v.is_empty() && v.len() <= 8).then_some(v)
}

/// Whether a text typed anywhere is likely meant as a graph.
pub fn looks(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    if ["graph ", "plot "].iter().any(|p| t.starts_with(p)) {
        return read_all(&t).is_some();
    }
    if t.contains('=') && is_named(&t) {
        return false;
    }
    let part = t.contains(['^', '+', '*', '/', '(', '=', '²', '³', '|']) || t.contains(" - ") || t.starts_with("sin ") || t.starts_with("cos ") || t.starts_with("tan ");
    part && t.contains(['x', 'θ']) && read_all(&t).is_some_and(|c| c.iter().any(|c| match &c.kind {
        Kind::Of(x) => x.has('x'),
        _ => true,
    }))
}

impl Curve {
    pub fn at(&self, x: f64) -> f64 {
        if let Kind::Of(f) = &self.kind { f.eval(&[('x', x)]) } else { f64::NAN }
    }

    /// Lines to draw, in pixels of a `w` by `h` picture.
    pub fn lines(&self, v: &View, w: f64, h: f64) -> Vec<Vec<(f32, f32)>> {
        let k = w / (2.0 * v.reach);
        let px = |x: f64, y: f64| (((x - v.x) * k + w / 2.0) as f32, (h / 2.0 - (y - v.y) * k).clamp(-h, 2.0 * h) as f32);
        let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
        match &self.kind {
            Kind::At(x) => out.push(vec![px(*x, v.y + h / k), px(*x, v.y - h / k)]),
            Kind::Of(_) => {
                let step = 0.5 / k;
                let x0 = v.x - v.reach;
                let mut run: Vec<(f32, f32)> = Vec::new();
                let mut last = (0.0, f64::NAN);
                for i in 0..=(w * 2.0) as usize {
                    let x = x0 + i as f64 * step;
                    let y = self.at(x);
                    if !y.is_finite() {
                        // Go as near to the edge of where it exists as can be.
                        if last.1.is_finite() {
                            let e = self.edge(last.0, x);
                            run.push(px(e, self.at(e)));
                        }
                        out.push(std::mem::take(&mut run));
                    } else {
                        if !last.1.is_finite() && i > 0 {
                            let e = self.edge(x, last.0);
                            run.push(px(e, self.at(e)));
                        } else if last.1.is_finite() && (y - last.1).abs() * k > 4.0 && self.jumps(last, (x, y)) {
                            out.push(std::mem::take(&mut run));
                        }
                        run.push(px(x, y));
                    }
                    last = (x, y);
                }
                out.push(run);
            }
            Kind::Around(f) => {
                let mut run = Vec::new();
                for i in 0..=7200 {
                    let a = i as f64 * std::f64::consts::PI / 600.0;
                    let r = f.eval(&[('θ', a)]);
                    if r.is_finite() {
                        run.push(px(r * a.cos(), r * a.sin()));
                    } else {
                        out.push(std::mem::take(&mut run));
                    }
                }
                out.push(run);
            }
            Kind::Where(f) => {
                const CELL: f64 = 3.0;
                let (nx, ny) = ((w / CELL) as usize + 2, (h / CELL) as usize + 2);
                let at = |i: usize, j: usize| f.eval(&[('x', (i as f64 * CELL - w / 2.0) / k + v.x), ('y', (h / 2.0 - j as f64 * CELL) / k + v.y)]);
                let mut top: Vec<f64> = (0..nx).map(|i| at(i, 0)).collect();
                for j in 1..ny {
                    let row: Vec<f64> = (0..nx).map(|i| at(i, j)).collect();
                    for i in 1..nx {
                        let c = [top[i - 1], top[i], row[i], row[i - 1]];
                        if c.iter().any(|v| !v.is_finite()) || c.iter().all(|v| *v > 0.0) || c.iter().all(|v| *v <= 0.0) {
                            continue;
                        }
                        let (x, y) = ((i - 1) as f64 * CELL, (j - 1) as f64 * CELL);
                        let corner = [(x, y), (x + CELL, y), (x + CELL, y + CELL), (x, y + CELL)];
                        let mut cut: Vec<(f32, f32)> = Vec::new();
                        for e in 0..4 {
                            let (a, b) = (c[e], c[(e + 1) % 4]);
                            if (a > 0.0) != (b > 0.0) {
                                let t = a / (a - b);
                                let (p, q) = (corner[e], corner[(e + 1) % 4]);
                                cut.push(((p.0 + (q.0 - p.0) * t) as f32, (p.1 + (q.1 - p.1) * t) as f32));
                            }
                        }
                        out.extend(cut.chunks_exact(2).map(<[_]>::to_vec));
                    }
                    top = row;
                }
            }
        }
        out.retain(|l| l.len() > 1);
        out
    }

    /// The last x from `a` towards `b` where the curve still has a value.
    fn edge(&self, a: f64, b: f64) -> f64 {
        let (mut a, mut b) = (a, b);
        for _ in 0..40 {
            let m = (a + b) / 2.0;
            if self.at(m).is_finite() { a = m } else { b = m }
        }
        a
    }

    /// Whether the curve breaks between two points rather than climbing.
    fn jumps(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        let (mut p, mut q) = (a, b);
        let whole = (b.1 - a.1).abs();
        for _ in 0..24 {
            let m = (p.0 + q.0) / 2.0;
            let y = self.at(m);
            if !y.is_finite() {
                return true;
            }
            if (y - p.1).abs() > (q.1 - y).abs() { q = (m, y) } else { p = (m, y) }
        }
        (q.1 - p.1).abs() > whole * 0.5
    }

    fn slope(&self, x: f64, h: f64) -> f64 {
        (self.at(x + h) - self.at(x - h)) / (2.0 * h)
    }
}

/// Zeros, highest and lowest points, and where curves meet, within a view.
pub fn marks(curves: &[Curve], v: &View, tall: f64) -> Vec<(usize, Mark, f64, f64)> {
    let mut out = Vec::new();
    let (a, b) = (v.x - v.reach, v.x + v.reach);
    let add = |out: &mut Vec<(usize, Mark, f64, f64)>, i: usize, m: Mark, x: f64, y: f64| {
        let near = |p: &(usize, Mark, f64, f64)| (p.2 - x).abs() < v.reach * 0.012 && (p.3 - y).abs() < v.reach * 0.012;
        if (y - v.y).abs() < tall && !out.iter().any(near) {
            out.push((i, m, x, y));
        }
    };
    let of: Vec<(usize, &Curve)> = curves.iter().enumerate().filter(|c| matches!(&c.1.kind, Kind::Of(f) if f.has('x'))).collect();
    let few = |z: Vec<f64>| if z.len() > 24 { Vec::new() } else { z };
    for (i, c) in &of {
        for x in few(zeros(&|x| c.at(x), a, b, 700)) {
            add(&mut out, *i, Mark::Zero, x, 0.0);
        }
        let h = v.reach * 1e-5;
        for x in few(zeros(&|x| c.slope(x, h), a, b, 700)) {
            let (y, l, r) = (c.at(x), c.at(x - h * 300.0), c.at(x + h * 300.0));
            if y > l && y > r {
                add(&mut out, *i, Mark::Top, x, y);
            } else if y < l && y < r {
                add(&mut out, *i, Mark::Bottom, x, y);
            }
        }
    }
    for (n, (i, c)) in of.iter().enumerate() {
        for (_, d) in &of[n + 1..] {
            if c.kind != d.kind {
                for x in few(zeros(&|x| c.at(x) - d.at(x), a, b, 700)) {
                    add(&mut out, *i, Mark::Cross, x, c.at(x));
                }
            }
        }
    }
    out
}

/// A distance between grid lines that reads well, and whether it is in parts of π.
pub fn step(reach: f64, wide: f64, pi: bool) -> f64 {
    let want = 2.0 * reach * 72.0 / wide;
    if pi {
        let p = std::f64::consts::PI;
        if let Some(s) = [p / 4.0, p / 2.0, p, 2.0 * p, 5.0 * p, 10.0 * p].into_iter().find(|s| *s >= want) {
            return s;
        }
    }
    let e = 10f64.powf(want.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * e).find(|s| *s >= want).unwrap_or(e * 10.0)
}

/// Whether the curves turn on angles, so that π suits the axis.
pub fn angular(c: &[Curve]) -> bool {
    use crate::maths::expr::F;
    fn trig(x: &X) -> bool {
        matches!(x, X::Call(F::Sin | F::Cos | F::Tan, _)) || x.parts().into_iter().any(trig)
    }
    c.iter().any(|c| matches!(&c.kind, Kind::Of(f) if trig(f)))
}

/// A view that shows what matters of the curves.
pub fn fit(c: &[Curve], shape: f64) -> View {
    let reach = if angular(c) { 7.0 } else { 6.0 };
    let mut v = View { x: 0.0, y: 0.0, reach };
    if !c.iter().all(|c| matches!(c.kind, Kind::Of(_))) {
        return v;
    }
    // Move and widen until zeros and turning points are inside.
    let far = View { reach: 40.0, ..v };
    let m: Vec<_> = marks(c, &far, 60.0).into_iter().filter(|m| m.2.abs() < 30.0).collect();
    if m.is_empty() || m.len() > 7 {
        return v;
    }
    let (x0, x1) = m.iter().fold((0.0f64, 0.0f64), |a, m| (a.0.min(m.2), a.1.max(m.2)));
    let (y0, y1) = m.iter().fold((0.0f64, 0.0f64), |a, m| (a.0.min(m.3), a.1.max(m.3)));
    v.x = (x0 + x1) / 2.0;
    v.y = (y0 + y1) / 2.0;
    v.reach = ((x1 - x0) * 0.75).max((y1 - y0) * 0.7 / shape).clamp(4.0, 60.0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves() {
        let c = read_all("sin(x), cos(x)").unwrap();
        assert_eq!(c.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["y = sin(x)", "y = cos(x)"]);
        let v = View { x: 0.0, y: 0.0, reach: 7.0 };
        let m = marks(&c, &v, 5.0);
        let n = |k: Mark| m.iter().filter(|m| m.1 == k).count();
        assert_eq!((n(Mark::Zero), n(Mark::Top), n(Mark::Bottom), n(Mark::Cross)), (9, 5, 4, 4), "{m:?}");
        assert!(matches!(read_all("x^2 + y^2 = 9").unwrap()[0].kind, Kind::Where(_)));
        assert!(matches!(read_all("r = 1 + cos(t)").unwrap()[0].kind, Kind::Around(_)));
        // tan is broken into its branches, and 1/x into two.
        assert_eq!(read_all("tan(x)").unwrap()[0].lines(&v, 400.0, 300.0).len(), 5);
        assert_eq!(read_all("1/x").unwrap()[0].lines(&v, 401.0, 300.0).len(), 2);
        assert!(!read_all("x^2+y^2=9").unwrap()[0].lines(&v, 400.0, 300.0).is_empty());
        for s in ["sin(x)", "x^2 - 3x", "y = 2x + 1", "x^2 + y^2 = 4", "plot x"] {
            assert!(looks(s), "{s}");
        }
        for s in ["firefox", "x", "2+2", "xterm (new)", "x-ray", "next + prev"] {
            assert!(!looks(s), "{s}");
        }
        let f = fit(&read_all("x^2 - 10x + 3").unwrap(), 0.7);
        assert!((f.x - 5.0).abs() < 1.0 && f.y < -5.0, "{f:?}");
    }
}
