//! The parts of SVG that icons use.

mod gradient;
mod parse;
mod shape;
mod value;
pub use value::color;

use crate::canvas::{Color, over, scale};
use crate::path::{Mask, Matrix, Path, Stroke, outline, rasterize};
use crate::picture::Picture;
use crate::shrink::Ask;
use parse::{Node, parse};
use shape::dashed;
use value::{Paint, declarations, length, link, numbers, paint, ratio, transform};
use std::collections::HashMap;

#[derive(Clone)]
struct Look {
    fill: Paint,
    stroke: Paint,
    color: Color,
    fill_opacity: f32,
    stroke_opacity: f32,
    width: f32,
    even_odd: bool,
    clip_even_odd: bool,
    cap: u8,
    join: u8,
    miter: f32,
    dash: Vec<f32>,
    dash_offset: f32,
    hidden: bool,
}

struct Ctx<'a> {
    ids: HashMap<&'a str, &'a Node>,
    css: Vec<(String, Vec<(String, String)>)>,
    w: usize,
    h: usize,
    view: (f32, f32),
    depth: usize,
}

/// Draw at `size` pixels on the longer side.
pub fn render(data: &[u8], size: usize) -> Option<Picture> {
    draw(data, size, None)
}

/// Only a part, which is drawn as sharp as it is wanted.
pub fn part(data: &[u8], ask: &Ask) -> Option<Picture> {
    draw(data, ask.w.max(ask.h), Some(ask))
}

fn draw(data: &[u8], size: usize, ask: Option<&Ask>) -> Option<Picture> {
    let mut text = String::from_utf8_lossy(data).into_owned();
    // Some old icons keep their styles in entities at the top of the file.
    let entities: Vec<(String, String)> = text
        .split("<!ENTITY")
        .skip(1)
        .filter_map(|e| {
            let mut q = e.splitn(3, '"');
            Some((format!("&{};", q.next()?.trim()), q.next()?.to_string()))
        })
        .collect();
    for (k, v) in entities.iter().take(200) {
        if text.len() < 4 << 20 {
            text = text.replace(k, v);
        }
    }
    let doc = parse(&text)?;
    let root = doc.kids.iter().find(|n| n.name == "svg")?;
    let vb: Vec<f32> = root.get("viewBox").map(numbers).unwrap_or_default();
    let (vx, vy, vw, vh) = if vb.len() == 4 && vb[2] > 0.0 && vb[3] > 0.0 {
        (vb[0], vb[1], vb[2], vb[3])
    } else {
        (0.0, 0.0, root.num("width", 100.0), root.num("height", 100.0))
    };
    if vw <= 0.0 || vh <= 0.0 || size == 0 || size > 4096 {
        return None;
    }
    let part = ask.and_then(|a| Some((a, a.part?)));
    let k = match part {
        Some((a, p)) => (a.w as f32 / (vw * (p[2] - p[0]))).min(a.h as f32 / (vh * (p[3] - p[1]))),
        None => size as f32 / vw.max(vh),
    };
    let (vx, vy) = part.map_or((vx, vy), |(_, p)| (vx + p[0] * vw, vy + p[1] * vh));
    let (w, h) = if let Some((a, _)) = part { (a.w.max(1), a.h.max(1)) } else { (((vw * k).round() as usize).max(1), ((vh * k).round() as usize).max(1)) };
    let mut ids = HashMap::new();
    let mut css = Vec::new();
    collect(&doc, &mut ids, &mut css);
    let mut ctx = Ctx { ids, css, w, h, view: (vw, vh), depth: 0 };
    let look = Look {
        fill: Paint::Color(Color::BLACK),
        stroke: Paint::None,
        color: Color::rgb(0xfcfcfc),
        fill_opacity: 1.0,
        stroke_opacity: 1.0,
        width: 1.0,
        even_odd: false,
        clip_even_odd: false,
        cap: 0,
        join: 0,
        miter: 4.0,
        dash: Vec::new(),
        dash_offset: 0.0,
        hidden: false,
    };
    let mut out = Picture::new(w, h);
    let m = Matrix::scale(k, k).then(&Matrix::translate(-vx, -vy));
    let look = ctx.look(root, &look).0;
    for n in &root.kids {
        ctx.draw(n, &m, &look, &mut out, None);
    }
    Some(out)
}

fn collect<'a>(n: &'a Node, ids: &mut HashMap<&'a str, &'a Node>, css: &mut Vec<(String, Vec<(String, String)>)>) {
    if let Some(id) = n.get("id") {
        ids.insert(id, n);
    }
    if n.name == "style" {
        for rule in n.text.split('}') {
            let Some((names, body)) = rule.split_once('{') else { continue };
            for s in names.split(',') {
                css.push((s.trim().to_string(), declarations(body)));
            }
        }
    }
    for k in &n.kids {
        collect(k, ids, css);
    }
}

impl<'a> Ctx<'a> {
    /// Attributes, then style sheets, then the inline style, over the parent's.
    fn props(&self, n: &Node) -> Vec<(String, String)> {
        let mut out = n.attrs.clone();
        if !self.css.is_empty() {
            let classes: Vec<&str> = n.get("class").unwrap_or("").split_whitespace().collect();
            for (sel, decl) in &self.css {
                let hit = match sel.as_bytes().first() {
                    Some(b'.') => classes.contains(&&sel[1..]),
                    Some(b'#') => n.get("id") == Some(&sel[1..]),
                    _ => *sel == n.name || sel == "*" || sel.split_once('.').is_some_and(|(t, c)| t == n.name && classes.contains(&c)),
                };
                if hit {
                    out.extend(decl.iter().cloned());
                }
            }
        }
        if let Some(s) = n.get("style") {
            out.extend(declarations(s));
        }
        out
    }

    fn look(&self, n: &Node, parent: &Look) -> (Look, f32, Option<String>, Option<String>) {
        let mut l = parent.clone();
        let (mut opacity, mut clip, mut mask) = (1.0, None, None);
        let props = self.props(n);
        if let Some(c) = props.iter().rev().find(|p| p.0 == "color").and_then(|p| color(&p.1)) {
            l.color = c;
        }
        for (k, v) in &props {
            if v == "inherit" {
                continue;
            }
            match k.as_str() {
                "fill" => l.fill = paint(v, l.color),
                "stroke" => l.stroke = paint(v, l.color),
                "fill-opacity" => l.fill_opacity = ratio(v),
                "stroke-opacity" => l.stroke_opacity = ratio(v),
                "opacity" => opacity = ratio(v),
                "stroke-width" => l.width = length(v, self.view.0),
                "fill-rule" => l.even_odd = v == "evenodd",
                "clip-rule" => l.clip_even_odd = v == "evenodd",
                "stroke-linecap" => l.cap = (v == "round") as u8 + 2 * (v == "square") as u8,
                "stroke-linejoin" => l.join = (v == "round") as u8 + 2 * (v == "bevel") as u8,
                "stroke-miterlimit" => l.miter = ratio(v),
                "stroke-dasharray" => l.dash = if v == "none" { Vec::new() } else { numbers(v) },
                "stroke-dashoffset" => l.dash_offset = length(v, self.view.0),
                "display" => l.hidden |= v == "none",
                "visibility" => l.hidden = v == "hidden",
                "clip-path" if v != "none" => clip = Some(link(v).to_string()),
                "mask" if v != "none" => mask = Some(link(v).to_string()),
                _ => {}
            }
        }
        (l, opacity, clip, mask)
    }

    fn draw(&mut self, n: &'a Node, m: &Matrix, parent: &Look, out: &mut Picture, clip: Option<&[u8]>) {
        if matches!(n.name.as_str(), "defs" | "clipPath" | "mask" | "linearGradient" | "radialGradient" | "style" | "metadata" | "title" | "filter" | "symbol" | "pattern" | "marker" | "namedview") || self.depth > 40 {
            return;
        }
        let (look, opacity, clip_id, mask_id) = self.look(n, parent);
        if (look.hidden && n.name != "g") || opacity <= 0.0 || (look.hidden && self.props(n).iter().any(|p| p.0 == "display" && p.1 == "none")) {
            return;
        }
        let m = n.get("transform").map_or(*m, |t| m.then(&transform(t)));
        let mut own: Option<Vec<u8>> = None;
        if let Some(c) = clip_id.and_then(|id| self.ids.get(id.as_str()).copied()) {
            own = Some(self.clip_mask(c, &m, &look));
        }
        if let Some(c) = mask_id.and_then(|id| self.ids.get(id.as_str()).copied()) {
            let mut p = Picture::new(self.w, self.h);
            let base = Look { fill: Paint::Color(Color::BLACK), stroke: Paint::None, ..look.clone() };
            self.depth += 1;
            for k in &c.kids {
                self.draw(k, &m, &base, &mut p, None);
            }
            self.depth -= 1;
            let luma = |p: u32| ((p >> 16 & 255) * 54 + (p >> 8 & 255) * 183 + (p & 255) * 19) >> 8;
            let v: Vec<u8> = p.px.iter().map(|p| luma(*p) as u8).collect();
            own = Some(combine(own, v));
        }
        if let (Some(a), Some(b)) = (&mut own, clip) {
            for (a, b) in a.iter_mut().zip(b) {
                *a = (*a as u32 * *b as u32 / 255) as u8;
            }
        }
        let clip = own.as_deref().or(clip);

        if matches!(n.name.as_str(), "g" | "svg" | "a" | "switch" | "use") {
            let mut m = m;
            let mut look = look;
            let mut kids: Vec<&'a Node> = n.kids.iter().collect();
            if n.name == "use" {
                m = m.then(&Matrix::translate(n.num("x", self.view.0), n.num("y", self.view.1)));
                let Some(t) = n.get("href").and_then(|h| self.ids.get(link(h)).copied()) else { return };
                if t.name == "symbol" {
                    kids = t.kids.iter().collect();
                    look = self.look(t, &look).0;
                } else {
                    kids = vec![t];
                }
            }
            self.depth += 1;
            if opacity < 0.999 {
                // The group fades as one, not each shape by itself.
                let mut layer = Picture::new(self.w, self.h);
                for k in kids {
                    self.draw(k, &m, &look, &mut layer, clip);
                }
                let a = (opacity * 255.0 + 0.5) as u32;
                for (o, p) in out.px.iter_mut().zip(&layer.px) {
                    if *p != 0 {
                        *o = over(*o, scale(*p, a));
                    }
                }
            } else {
                for k in kids {
                    self.draw(k, &m, &look, out, clip);
                }
            }
            self.depth -= 1;
            return;
        }
        let Some(path) = self.shape(n) else { return };
        if !matches!(look.fill, Paint::None) {
            let mask = path.fill(&m, look.even_odd, self.w, self.h);
            if let Paint::Link(id) = &look.fill
                && let Some(t) = self.ids.get(id.as_str()).copied().filter(|t| t.name == "pattern") {
                    self.pattern(t, &mask, look.fill_opacity * opacity, &m, &look, out, clip);
                    return;
                }
            self.apply(&mask, &look.fill, look.fill_opacity * opacity, &path, &m, out, clip);
        }
        if !matches!(look.stroke, Paint::None) && look.width > 0.0 {
            let st = Stroke { round_cap: look.cap == 1, square_cap: look.cap == 2, round_join: look.join == 1, bevel_join: look.join == 2, miter: look.miter };
            let mask = if look.dash.iter().sum::<f32>() > 0.0 {
                let polys = dashed(path.flatten(&m), &look.dash, look.dash_offset, m.size());
                rasterize(&outline(&polys, look.width * m.size(), st), false, self.w, self.h)
            } else {
                path.stroke(&m, look.width, st, self.w, self.h)
            };
            self.apply(&mask, &look.stroke, look.stroke_opacity * opacity, &path, &m, out, clip);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pattern(&mut self, t: &'a Node, mask: &Mask, opacity: f32, m: &Matrix, look: &Look, out: &mut Picture, clip: Option<&[u8]>) {
        let (w, h) = (t.num("width", self.view.0), t.num("height", self.view.1));
        let m = t.get("patternTransform").map_or(*m, |p| m.then(&transform(p)));
        if t.get("patternUnits") != Some("userSpaceOnUse") || w <= 0.0 || h <= 0.0 || self.depth > 4 {
            return;
        }
        let mut layer = Picture::new(self.w, self.h);
        let (nx, ny) = ((self.view.0 / w).ceil().min(12.0) as i32, (self.view.1 / h).ceil().min(12.0) as i32);
        self.depth += 1;
        for i in 0..nx * ny {
            let m = m.then(&Matrix::translate(t.num("x", 0.0) + (i % nx) as f32 * w, t.num("y", 0.0) + (i / nx) as f32 * h));
            for k in &t.kids {
                self.draw(k, &m, look, &mut layer, clip);
            }
        }
        self.depth -= 1;
        for y in 0..mask.h {
            for x in 0..mask.w {
                let i = (mask.y as usize + y) * self.w + mask.x as usize + x;
                out.px[i] = over(out.px[i], scale(layer.px[i], (mask.data[y * mask.w + x] as f32 * opacity) as u32));
            }
        }
    }

    fn clip_mask(&mut self, c: &'a Node, m: &Matrix, look: &Look) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h];
        let m = c.get("transform").map_or(*m, |t| m.then(&transform(t)));
        let m = if c.get("clipPathUnits") == Some("objectBoundingBox") { return vec![255; out.len()] } else { m };
        for k in &c.kids {
            let mut n = k;
            let mut km = k.get("transform").map_or(m, |t| m.then(&transform(t)));
            if k.name == "use" {
                let Some(t) = k.get("href").and_then(|h| self.ids.get(link(h)).copied()) else { continue };
                km = km.then(&Matrix::translate(k.num("x", self.view.0), k.num("y", self.view.1)));
                n = t;
                km = n.get("transform").map_or(km, |t| km.then(&transform(t)));
            }
            let Some(p) = self.shape(n) else { continue };
            let l = self.look(n, look).0;
            let mask = p.fill(&km, l.clip_even_odd, self.w, self.h);
            for y in 0..mask.h {
                let row = (mask.y as usize + y) * self.w + mask.x as usize;
                for x in 0..mask.w {
                    let o = &mut out[row + x];
                    *o = (*o).max(mask.data[y * mask.w + x]);
                }
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(&self, mask: &Mask, p: &Paint, opacity: f32, path: &Path, m: &Matrix, out: &mut Picture, clip: Option<&[u8]>) {
        if mask.w == 0 {
            return;
        }
        let k = (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let gradient = match p {
            Paint::Link(id) => match self.ids.get(id.as_str()).and_then(|g| self.gradient(g, path, m)) {
                Some(g) => Some(g),
                None => return,
            },
            _ => None,
        };
        let flat = if let Paint::Color(c) = p { scale(c.premul(), k) } else { 0 };
        for y in 0..mask.h {
            let py = mask.y as usize + y;
            for x in 0..mask.w {
                let mut v = mask.data[y * mask.w + x] as u32;
                if v == 0 {
                    continue;
                }
                let px = mask.x as usize + x;
                let i = py * self.w + px;
                if let Some(c) = clip {
                    v = v * c[i] as u32 / 255;
                }
                let c = match &gradient {
                    Some(g) => scale(g.at(px as f32 + 0.5, py as f32 + 0.5), k),
                    None => flat,
                };
                out.px[i] = over(out.px[i], scale(c, v));
            }
        }
    }
}

fn combine(a: Option<Vec<u8>>, mut b: Vec<u8>) -> Vec<u8> {
    if let Some(a) = a {
        for (b, a) in b.iter_mut().zip(a) {
            *b = (*b as u32 * a as u32 / 255) as u8;
        }
    }
    b
}

