//! What a page says is to be drawn, step by step.

use crate::color::Space;
use crate::image::{Image, missing};
use crate::layer::{Area, Blend, Cover, Layer, area as area_of, at, both, less, light, over as over_it, put, split};
use crate::room::Room;
use crate::shade::Shade;
use crate::{Doc, OneFace, With};
use engine::files::pdf::{Dict, Filter, Obj, Reader, is_space};
use paint::Picture;
use paint::path::{Mask, Matrix, Path, Poly, Pt, Seg, Stroke, dashed, outline, pt, rasterize};
use paint::picture::turned;
use paint::shrink::Ask;
use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

/// The thinnest that a line gets, in pixels.
const THIN: f32 = 0.8;
/// The most that a page says, in bytes, and how many pieces one outline has.
const LONGEST: usize = 64 << 20;
const PIECES: usize = 1 << 19;
/// More lengths than these no dashed line has.
const DASHES: usize = 64;
/// How much is done before it is asked whether to go on.
const WORK: usize = 32;

/// What a place is filled with.
#[derive(Clone)]
enum Paint {
    Solid(u32),
    Shade(Rc<Shade>),
    /// Something drawn beforehand, there where it belongs.
    Layer(Rc<Layer>),
    /// One tile, how to get from the picture to it, and its step.
    Tile(Rc<Layer>, Matrix),
    None,
}

/// A colour as it was said.
#[derive(Clone)]
struct Ink {
    space: Rc<Space>,
    color: u32,
    pattern: Option<Rc<Tiles>>,
    shade: Option<Rc<Shade>>,
}

/// A pattern of tiles.
struct Tiles {
    id: u32,
    /// From its own numbers to the picture.
    m: Matrix,
    bounds: [f32; 4],
    step: (f32, f32),
    /// It has no colour of its own.
    bare: bool,
    with: Rc<With>,
}

#[derive(Clone)]
struct Text {
    face: Option<OneFace>,
    size: f32,
    apart: f32,
    words: f32,
    wide: f32,
    lead: f32,
    rise: f32,
    mode: i32,
}

#[derive(Clone)]
struct State {
    m: Matrix,
    area: Area,
    clip: Option<Rc<Cover>>,
    fill: Ink,
    line: Ink,
    fill_alpha: f32,
    line_alpha: f32,
    blend: Blend,
    soft: Option<Rc<Cover>>,
    width: f32,
    how: Stroke,
    dash: (Vec<f32>, f32),
    text: Text,
}

struct Page<'d, 'a> {
    doc: &'d Doc<'a>,
    layers: Vec<Layer>,
    over: &'d dyn Fn() -> bool,
    gone: bool,
    /// Pages within pages.
    /// The pages within the page that are being drawn: none of them has itself in it.
    inside: Vec<u32>,
    /// How much was done since it was last asked whether to go on.
    work: usize,
    /// The last pattern that was drawn, and for which area.
    last: Option<(u32, Matrix, u32, Area, Paint)>,
}

/// What one run through some of these steps keeps to itself.
struct Run {
    with: Rc<With>,
    /// Where patterns begin.
    base: Matrix,
    /// Colours are not to be changed.
    bare: bool,
}

/// Letters that are to become a clip.
#[derive(Default)]
struct Cutting {
    polys: Vec<Poly>,
    room: Room,
}

pub fn draw(doc: &Doc, d: &Dict, m: Matrix, on: Layer, over: &dyn Fn() -> bool) -> Option<Layer> {
    let f = &doc.file;
    let area = on.area();
    let with = Rc::new(With::new(f.dict(doc.of(d, "Resources").as_ref()).unwrap_or_default()));
    let mut p = Page { doc, layers: vec![on], over, gone: false, inside: Vec::new(), work: 0, last: None };
    // All of them are one.
    let mut b = Vec::new();
    let all = match f.real(d.get("Contents")) {
        Some(Obj::List(v)) => v,
        _ => d.get("Contents").cloned().into_iter().collect(),
    };
    for o in all {
        if let Obj::Ref(id) = o
            && b.len() < LONGEST
            && !over()
            && let Some(s) = f.stream(id)
        {
            if b.is_empty() {
                b = s.1;
            } else {
                b.push(b'\n');
                b.extend(s.1);
            }
        }
    }
    // What is mixed with what is below it is not to be mixed with the paper.
    let alone = f.dict(d.get("Group")).is_some() && p.blends(&with);
    if alone {
        p.top().px.fill(0);
    }
    if let Some(_room) = Room::of(b.len()) {
        p.run(&b, &Run { with, base: m, bare: false }, State::new(m, area));
    }
    drop(b);
    if alone {
        p.top().px.iter_mut().for_each(|p| *p = over_it(0xffff_ffff, *p));
    }
    for o in f.list(d.get("Annots")).unwrap_or_default().iter().take(5000) {
        if p.stop() {
            break;
        }
        p.note(o, State::new(m, area));
    }
    p.layers.pop()
}

impl State {
    fn new(m: Matrix, area: Area) -> State {
        let ink = Ink { space: Rc::new(Space::Gray), color: 0xff00_0000, pattern: None, shade: None };
        State {
            m,
            area,
            clip: None,
            fill: ink.clone(),
            line: ink,
            fill_alpha: 1.0,
            line_alpha: 1.0,
            blend: Blend::Normal,
            soft: None,
            width: 1.0,
            how: Stroke { miter: 10.0, ..Stroke::PLAIN },
            dash: (Vec::new(), 0.0),
            text: Text { face: None, size: 0.0, apart: 0.0, words: 0.0, wide: 1.0, lead: 0.0, rise: 0.0, mode: 0 },
        }
    }

    /// Only what is within these as well.
    fn cut(&mut self, polys: &[Poly], even_odd: bool) {
        // One that is a rectangle needs no mask.
        if let [p] = polys
            && let Some([x0, y0, x1, y1]) = rect(&p.pts)
        {
            let q = |a: f32, b: f32| {
                let (lo, hi) = (a.clamp(-1e6, 1e6).round() as i32, b.clamp(-1e6, 1e6).round() as i32);
                if hi > lo { (lo, hi) } else { (a.clamp(-1e6, 1e6).floor() as i32, a.clamp(-1e6, 1e6).floor() as i32 + (b > a) as i32) }
            };
            let ((x0, x1), (y0, y1)) = (q(x0, x1), q(y0, y1));
            self.area = self.area.and(&Area { x0, y0, x1, y1 });
            return;
        }
        let mut m = cover(polys, even_odd, &self.area);
        if let Some(c) = &self.clip {
            m.also(|x, y| at(c, x, y));
        }
        self.area = self.area.and(&area_of(&m));
        self.clip = Some(Rc::new(m));
    }
}

/// The bounds of something with four corners and straight sides.
fn rect(p: &[Pt]) -> Option<[f32; 4]> {
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    let p = if p.len() == 5 && same(p[0].x, p[4].x) && same(p[0].y, p[4].y) { &p[..4] } else { p };
    let [a, b, c, d] = p else { return None };
    let one = same(a.y, b.y) && same(b.x, c.x) && same(c.y, d.y) && same(d.x, a.x);
    let two = same(a.x, b.x) && same(b.y, c.y) && same(c.x, d.x) && same(d.y, a.y);
    (one || two).then(|| [a.x.min(c.x), a.y.min(c.y), a.x.max(c.x), a.y.max(c.y)])
}

/// How much of each pixel is covered, there where the area is.
fn cover(polys: &[Poly], even_odd: bool, a: &Area) -> Cover {
    let shifted: Vec<Poly>;
    let polys = if (a.x0, a.y0) == (0, 0) {
        polys
    } else {
        let off = pt(a.x0 as f32, a.y0 as f32);
        shifted = polys.iter().map(|p| Poly { pts: p.pts.iter().map(|p| pt(p.x - off.x, p.y - off.y)).collect(), closed: p.closed }).collect();
        &shifted
    };
    let mut m = rasterize(polys, even_odd, a.w(), a.h());
    m.x += a.x0;
    m.y += a.y0;
    Cover::of(m)
}

fn corners(b: &[f32; 4], m: &Matrix) -> [Pt; 4] {
    [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])].map(|(x, y)| m.apply(pt(x, y)))
}

fn bounds(p: &[Pt]) -> [f32; 4] {
    p.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)])
}

fn outward(b: [f32; 4]) -> Area {
    let q = |v: f32| v.clamp(-1e6, 1e6);
    Area { x0: q(b[0]).floor() as i32, y0: q(b[1]).floor() as i32, x1: q(b[2]).ceil() as i32, y1: q(b[3]).ceil() as i32 }
}

fn quad(p: [Pt; 4]) -> Vec<Poly> {
    vec![Poly { pts: p.to_vec(), closed: true }]
}

fn matrix(v: Option<Vec<f32>>) -> Matrix {
    v.and_then(|v| v.try_into().ok()).map_or(Matrix::IDENTITY, Matrix)
}

impl<'a> Page<'_, 'a> {
    fn top(&mut self) -> &mut Layer {
        self.layers.last_mut().expect("there is always one")
    }

    /// Whether to go no further: it takes too long, or is no longer wanted.
    fn stop(&mut self) -> bool {
        self.work += 1;
        if self.work >= WORK {
            self.work = 0;
            self.gone |= (self.over)();
        }
        self.gone
    }

    /// Put colours there where a mask is.
    fn paint(&mut self, s: &State, m: &Mask, with: &Paint, alpha: f32) {
        let a = s.area.and(&area_of(m)).and(&self.top().area());
        let alpha = (alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if a.empty() || alpha == 0 || matches!(with, Paint::None) {
            return;
        }
        let (clip, soft, blend) = (s.clip.as_deref().map(|c| &**c), s.soft.as_deref().map(|c| &**c), s.blend);
        for y in a.y0..a.y1 {
            self.work += a.w() >> 12;
            // Each pixel of these can take long.
            if matches!(with, Paint::Shade(_)) && self.stop() {
                return;
            }
            let from = (y - m.y) as usize * m.w + (a.x0 - m.x) as usize;
            let cov = &m.data[from..from + a.w()];
            let row = self.top().row(y, a.x0, a.x1);
            for ((x, c), d) in (a.x0..a.x1).zip(cov).zip(row) {
                if *c == 0 {
                    continue;
                }
                let mut k = *c as u32;
                for m in [clip, soft].into_iter().flatten() {
                    k = both(k as u8, at(m, x, y)) as u32;
                }
                if alpha < 255 {
                    k = both(k as u8, alpha as u8) as u32;
                }
                if k == 0 {
                    continue;
                }
                let c = match with {
                    Paint::Solid(c) => *c,
                    Paint::Shade(s) => s.color(x, y),
                    Paint::Layer(l) => l.get(x, y),
                    Paint::Tile(l, back) => {
                        let p = back.apply(pt(x as f32 + 0.5, y as f32 + 0.5));
                        let q = |v: f32, n: usize| (((v - v.floor()) * n as f32) as usize).min(n - 1);
                        l.px[q(p.y, l.h) * l.w + q(p.x, l.w)]
                    }
                    Paint::None => 0,
                };
                put(d, if k == 255 { c } else { less(c, k) }, blend);
            }
        }
    }

    /// What an ink is, there where it is needed.
    fn ink(&mut self, i: &Ink, a: &Area) -> Paint {
        if let Some(s) = &i.shade {
            return Paint::Shade(s.clone());
        }
        let Some(t) = &i.pattern else {
            return if matches!(&*i.space, Space::Pattern(_) | Space::None(_)) { Paint::None } else { Paint::Solid(i.color) };
        };
        let color = if t.bare { i.color } else { 0 };
        if let Some((id, m, c, had, p)) = &self.last
            && (*id, *m, *c) == (t.id, t.m, color)
            && (matches!(p, Paint::Tile(..)) || had.holds(a))
        {
            return p.clone();
        }
        let p = self.tiles(t, i, a);
        self.last = Some((t.id, t.m, color, *a, p.clone()));
        p
    }

    fn tiles(&mut self, t: &Tiles, i: &Ink, a: &Area) -> Paint {
        let (Some(back), Some((_, b))) = (t.m.invert(), self.doc.file.stream(t.id)) else { return Paint::None };
        let Some(_room) = Room::of(b.len()) else { return Paint::None };
        if self.inside.len() > 8 || self.inside.contains(&t.id) || a.empty() {
            return Paint::None;
        }
        // Which of them are seen.
        let seen = bounds(&corners(&[a.x0 as f32, a.y0 as f32, a.x1 as f32, a.y1 as f32], &back));
        let range = |lo: f32, hi: f32, from: f32, to: f32, step: f32| (((lo - to) / step).floor() as i64, ((hi - from) / step).ceil() as i64);
        let (x0, x1) = range(seen[0], seen[2], t.bounds[0], t.bounds[2], t.step.0);
        let (y0, y1) = range(seen[1], seen[3], t.bounds[1], t.bounds[3], t.step.1);
        let one = |page: &mut Self, m: Matrix, on: Area| {
            let mut s = State::new(m, on);
            s.cut(&quad(corners(&t.bounds, &m)), false);
            if t.bare {
                let ink = Ink { space: Rc::new(Space::Rgb), color: i.color, pattern: None, shade: None };
                (s.fill, s.line) = (ink.clone(), ink);
            }
            page.run(&b, &Run { with: t.with.clone(), base: m, bare: t.bare }, s);
        };
        let p = if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= 30 {
            let Some(l) = Layer::new(a, 0) else { return Paint::None };
            self.layers.push(l);
            self.inside.push(t.id);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    one(self, t.m.then(&Matrix::translate(x as f32 * t.step.0, y as f32 * t.step.1)), *a);
                }
            }
            self.layers.pop().map_or(Paint::None, |l| Paint::Layer(Rc::new(l)))
        } else {
            // One of them as a picture, taken again and again.
            let long = |x: f32, y: f32| ((t.m.0[0] * x + t.m.0[2] * y).hypot(t.m.0[1] * x + t.m.0[3] * y).round()).clamp(1.0, 2000.0);
            let (w, h) = (long(t.step.0, 0.0), long(0.0, t.step.1));
            let on = Area { x0: 0, y0: 0, x1: w as i32, y1: h as i32 };
            // From its numbers to the picture of it, which begins where it does.
            let m = Matrix::scale(w / t.step.0, h / t.step.1).then(&Matrix::translate(-t.bounds[0], -t.bounds[1]));
            let Some(l) = Layer::new(&on, 0) else { return Paint::None };
            self.layers.push(l);
            self.inside.push(t.id);
            // Those beside it may reach into it.
            let over = |from: f32, to: f32, step: f32| (((to - from) / step.abs() - 0.01).ceil() as i64 - 1).clamp(0, 2);
            let (ox, oy) = (over(t.bounds[0], t.bounds[2], t.step.0), over(t.bounds[1], t.bounds[3], t.step.1));
            for y in -oy..=0 {
                for x in -ox..=0 {
                    one(self, m.then(&Matrix::translate(x as f32 * t.step.0.abs(), y as f32 * t.step.1.abs())), on);
                }
            }
            let to = Matrix::scale(1.0 / t.step.0, 1.0 / t.step.1).then(&Matrix::translate(-t.bounds[0], -t.bounds[1])).then(&back);
            self.layers.pop().map_or(Paint::None, |l| Paint::Tile(Rc::new(l), to))
        };
        self.inside.pop();
        p
    }

    fn fill(&mut self, s: &State, polys: &mut [Poly], even_odd: bool) {
        // Thin ones are often meant as lines, and are to be seen.
        for p in polys.iter_mut() {
            if let Some(b) = rect(&p.pts) {
                let mut b = b;
                for i in 0..2 {
                    if b[i + 2] - b[i] < 1.0 {
                        let wide = (b[i + 2] - b[i]).max(THIN);
                        b[i] = ((b[i] + b[i + 2]) / 2.0).floor();
                        b[i + 2] = b[i] + wide;
                        p.pts = corners(&b, &Matrix::IDENTITY).to_vec();
                    }
                }
            }
        }
        let m = cover(polys, even_odd, &s.area);
        let with = self.ink(&s.fill, &s.area.and(&area_of(&m)));
        self.paint(s, &m, &with, s.fill_alpha);
    }

    fn stroke(&mut self, s: &State, path: &Path) {
        let m = lines(s, path, &s.m);
        let m = cover(&m, false, &s.area);
        let with = self.ink(&s.line, &s.area.and(&area_of(&m)));
        self.paint(s, &m, &with, s.line_alpha);
    }

    /// Draw within a layer of its own, and lay that over what is there.
    fn apart(&mut self, s: &State, bounds: &Area, inner: impl FnOnce(&mut Self, State)) {
        let a = s.area.and(bounds);
        if a.empty() {
            return;
        }
        let Some(l) = Layer::new(&a, 0) else { return };
        self.layers.push(l);
        let mut own = s.clone();
        (own.area, own.clip, own.soft, own.blend, own.fill_alpha, own.line_alpha) = (a, None, None, Blend::Normal, 1.0, 1.0);
        inner(self, own);
        if let Some(l) = self.layers.pop() {
            self.lay(s, Rc::new(l), s.fill_alpha);
        }
    }

    fn lay(&mut self, s: &State, l: Rc<Layer>, alpha: f32) {
        let all = Cover::all(&l.area());
        self.paint(s, &all, &Paint::Layer(l), alpha);
    }

    /// A page within a page.
    fn form(&mut self, id: u32, d: &Dict, s: &State, r: &Run, bare: bool) {
        let f = &self.doc.file;
        if self.inside.len() > 12 || self.inside.contains(&id) {
            return;
        }
        let Some((_, b)) = f.stream(id) else { return };
        let Some(_room) = Room::of(b.len()) else { return };
        let mut s = s.clone();
        s.m = s.m.then(&matrix(f.numbers(d.get("Matrix"))));
        if let Some(Ok(b)) = f.numbers(d.get("BBox")).map(<[f32; 4]>::try_from) {
            s.cut(&quad(corners(&b, &s.m)), false);
        }
        if s.area.empty() {
            return;
        }
        let with = f.dict(d.get("Resources")).map_or_else(|| r.with.clone(), |d| Rc::new(With::new(d)));
        let r = Run { with, base: s.m, bare: bare || r.bare };
        let group = f.dict(d.get("Group")).filter(|g| f.real(g.get("S")).as_ref().and_then(Obj::name) == Some("Transparency"));
        let whole = s.blend == Blend::Normal && s.soft.is_none() && s.fill_alpha >= 1.0;
        let alone = group.as_ref().is_some_and(|g| f.real(g.get("I")) == Some(Obj::Word("true".into())));
        self.inside.push(id);
        if group.is_some() && (!whole || alone && self.blends(&r.with)) {
            let a = s.area;
            self.apart(&s, &a, |p, own| p.run(&b, &r, own));
        } else {
            self.run(&b, &r, s);
        }
        self.inside.pop();
    }

    /// Whether colours are mixed with what is below them.
    fn blends(&self, with: &With) -> bool {
        let f = &self.doc.file;
        let all = f.dict(with.all.get("ExtGState")).unwrap_or_default();
        all.0.iter().any(|g| {
            f.dict(Some(&g.1)).is_some_and(|g| g.get("BM").is_some_and(|b| !matches!(f.real(Some(b)), Some(Obj::Name(n)) if n == "Normal" || n == "Compatible")))
        })
    }

    /// How much is let through, by what a page within the page looks like.
    fn soft(&mut self, d: &Dict, s: &State, r: &Run) -> Option<Rc<Cover>> {
        let f = &self.doc.file;
        let Some(Obj::Ref(id)) = d.get("G") else { return None };
        let g = f.packed(*id)?.dict;
        let bright = f.real(d.get("S")).as_ref().and_then(Obj::name) == Some("Luminosity");
        let mut ground = 0;
        if bright {
            let space = f.dict(g.get("Group")).and_then(|g| r.with.space(f, g.get("CS")));
            ground = match (space, f.numbers(d.get("BC"))) {
                (Some(s), Some(c)) => s.color(&c),
                _ => 0xff00_0000,
            };
        }
        let turn = d.get("TR").and_then(|o| crate::func::Func::read(f, Some(o)));
        let mut own = State::new(s.m, s.area);
        own.text = s.text.clone();
        self.layers.push(Layer::new(&s.area, ground)?);
        // As if it were no group: this layer is one already.
        let mut g = g;
        g.0.retain(|e| e.0 != "Group");
        self.form(*id, &g, &own, r, false);
        let l = self.layers.pop()?;
        let mut out = Vec::new();
        let all: Vec<u8> = (0..256)
            .map(|v| match &turn {
                Some(t) => {
                    t.eval(&[v as f32 / 255.0], &mut out);
                    (out.first().copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
                }
                None => v as u8,
            })
            .collect();
        let one = |p: &u32| all[if bright { (light(split(*p).0) * 255.0 + 0.5).min(255.0) as usize } else { (p >> 24) as usize }];
        Some(Rc::new(Cover::of(Mask { x: l.x, y: l.y, w: l.w, h: l.h, data: l.px.iter().map(one).collect() })))
    }

    fn picture(&mut self, i: &Image, s: &State, r: &Run) {
        let place = quad(corners(&[0.0, 0.0, 1.0, 1.0], &s.m));
        let b = bounds(&place[0].pts);
        let a = outward([b[0] + 0.01, b[1] + 0.01, b[2] - 0.01, b[3] - 0.01]);
        let a = Area { x1: a.x1.max(a.x0 + 1), y1: a.y1.max(a.y0 + 1), ..a };
        let seen = s.area.and(&a);
        if seen.empty() || (self.over)() {
            return;
        }
        let f = &self.doc.file;
        self.work += WORK;
        if let Some(turn) = Image::turned(&s.m) {
            let Some(room) = Room::list::<u32>(seen.w() * seen.h()) else { return };
            let part = |v: i32, lo: i32, hi: i32| (v - lo) as f32 / (hi - lo) as f32;
            let part = [part(seen.x0, a.x0, a.x1), part(seen.y0, a.y0, a.y1), part(seen.x1, a.x0, a.x1), part(seen.y1, a.y0, a.y1)];
            let ask = Ask { w: seen.w(), h: seen.h(), part: Some(part) }.before(turn);
            let p = i.make(f, &ask, &r.with, self.over).map_or_else(|| missing(seen.w(), seen.h()), |p| turned(p, turn));
            if (p.w, p.h) != (seen.w(), seen.h()) {
                return;
            }
            if i.stencil {
                let m = Cover::of(Mask { x: seen.x0, y: seen.y0, w: p.w, h: p.h, data: p.px.iter().map(|p| (p >> 24) as u8).collect() });
                let with = self.ink(&s.fill, &seen);
                self.paint(s, &m, &with, s.fill_alpha);
            } else {
                self.lay(s, Rc::new(Layer::of(seen.x0, seen.y0, p, room)), s.fill_alpha);
            }
            return;
        }
        // Turned by some other angle: as large as it will be seen, then taken
        // from there pixel by pixel.
        let [ma, mb, mc, md, ..] = s.m.0;
        let k = (4e6 / (i.w * i.h) as f32).sqrt().min(1.0);
        let size = |v: f32, n: usize| (v.ceil().min(n as f32 * k) as usize).max(1);
        let ask = Ask { w: size(ma.hypot(mb), i.w), h: size(mc.hypot(md), i.h), part: Some([0.0, 0.0, 1.0, 1.0]) };
        let (Some(back), Some(_room)) = (s.m.invert(), Room::list::<u32>(ask.w * ask.h)) else { return };
        let p = i.make(f, &ask, &r.with, self.over).unwrap_or_else(|| missing(1, 1));
        let Some(mut l) = Layer::new(&seen, 0) else { return };
        for y in seen.y0..seen.y1 {
            for (x, o) in (seen.x0..seen.x1).zip(l.row(y, seen.x0, seen.x1)) {
                let q = back.apply(pt(x as f32 + 0.5, y as f32 + 0.5));
                if q.x > -0.1 && q.x < 1.1 && q.y > -0.1 && q.y < 1.1 {
                    *o = near(&p, q.x * p.w as f32 - 0.5, (1.0 - q.y) * p.h as f32 - 0.5);
                }
            }
        }
        let mut m = cover(&place, false, &s.area);
        if i.stencil {
            m.also(|x, y| (l.get(x, y) >> 24) as u8);
            let with = self.ink(&s.fill, &seen);
            self.paint(s, &m, &with, s.fill_alpha);
        } else {
            self.paint(s, &m, &Paint::Layer(Rc::new(l)), s.fill_alpha);
        }
    }

    /// Whether something is only there to be switched on.
    fn hidden(&self, o: Option<&Obj>) -> bool {
        let f = &self.doc.file;
        if self.doc.hidden.is_empty() {
            return false;
        }
        let off = |o: &Obj| matches!(o, Obj::Ref(id) if self.doc.hidden.contains(id));
        let Some(o) = o else { return false };
        if off(o) {
            return true;
        }
        let Some(d) = f.dict(Some(o)) else { return false };
        if let Some(v) = f.list(d.get("VE")) {
            return !self.shown(&v, 0, &Cell::new(0));
        }
        let Some(g) = d.get("OCGs") else { return false };
        let all = f.list(Some(g)).unwrap_or(vec![g.clone()]);
        let gone = all.iter().filter(|o| off(o)).count();
        !all.is_empty()
            && match f.real(d.get("P")).as_ref().and_then(Obj::name) {
                Some("AllOn") => gone > 0,
                Some("AnyOff") => gone == 0,
                Some("AllOff") => gone < all.len(),
                _ => gone == all.len(),
            }
    }

    /// "[/And 5 0 R [/Not 6 0 R]]"
    fn shown(&self, v: &[Obj], deep: usize, had: &Cell<usize>) -> bool {
        had.set(had.get() + 1);
        let one = |o: &Obj| match (o, self.doc.file.real(Some(o))) {
            (Obj::Ref(id), _) if self.doc.hidden.contains(id) => false,
            // One can be within itself.
            (_, Some(Obj::List(v))) if deep < 20 && had.get() < 1000 => self.shown(&v, deep + 1, had),
            _ => true,
        };
        let Some((how, all)) = v.split_first() else { return true };
        match how.name() {
            Some("Not") => !all.iter().all(one),
            Some("Or") => all.iter().any(one),
            _ => all.iter().all(one),
        }
    }

    /// Something written or drawn onto a page afterwards.
    fn note(&mut self, o: &Obj, mut s: State) {
        let f = &self.doc.file;
        let Some(d) = f.dict(Some(o)) else { return };
        let flags = f.number(d.get("F")).unwrap_or(0.0) as u32;
        // Hidden, or not to be seen.
        if flags & 0b10_0010 != 0 || f.real(d.get("Subtype")).as_ref().and_then(Obj::name) == Some("Popup") || self.hidden(d.get("OC")) {
            return;
        }
        let Some(mut look) = f.dict(d.get("AP")).and_then(|a| a.get("N").cloned()) else { return self.mark(&d, s) };
        let id = |o: &Obj| if let Obj::Ref(id) = o { f.packed(*id).map(|p| (*id, p.dict)) } else { None };
        if id(&look).is_none() {
            let Some(Obj::Name(n)) = f.real(d.get("AS")) else { return };
            let Some(o) = f.dict(Some(&look)).and_then(|l| l.get(&n).cloned()) else { return };
            look = o;
        }
        let (Some((id, form)), Some(r)) = (id(&look), f.numbers(d.get("Rect")).filter(|r| r.len() == 4)) else { return };
        let Some(Ok(b)) = f.numbers(form.get("BBox")).map(<[f32; 4]>::try_from) else { return };
        // Its bounds, turned as it says, are fitted into the place it has.
        let b = bounds(&corners(&b, &matrix(f.numbers(form.get("Matrix")))));
        let (rx, ry) = (r[0].min(r[2]), r[1].min(r[3]));
        let fit = |n: f32, o: f32| if o > 0.0 { n / o } else { 1.0 };
        let (kx, ky) = (fit((r[2] - r[0]).abs(), b[2] - b[0]), fit((r[3] - r[1]).abs(), b[3] - b[1]));
        s.m = s.m.then(&Matrix([kx, 0.0, 0.0, ky, rx - b[0] * kx, ry - b[1] * ky]));
        let r = Run { with: Rc::new(With::new(Dict::default())), base: s.m, bare: false };
        self.form(id, &form, &s, &r, false);
    }

    /// One that only says what it is, not what it looks like.
    fn mark(&mut self, d: &Dict, mut s: State) {
        let f = &self.doc.file;
        let color = |k: &str| {
            let c = f.numbers(d.get(k))?;
            Some(match c.len() {
                1 => Space::Gray.color(&c),
                3 => Space::Rgb.color(&c),
                4 => Space::Cmyk.color(&c),
                _ => return None,
            })
        };
        let kind = f.real(d.get("Subtype")).and_then(|k| k.name().map(String::from)).unwrap_or_default();
        let (inside, style) = (color("IC"), f.dict(d.get("BS")).unwrap_or_default());
        let border = f.list(d.get("Border")).unwrap_or_default();
        s.width = f.number(style.get("W").or(border.get(2))).unwrap_or(1.0);
        s.line.color = color("C").unwrap_or(0xff00_0000);
        s.fill.color = inside.unwrap_or(s.line.color);
        s.line_alpha = f.number(d.get("CA")).unwrap_or(1.0);
        s.fill_alpha = s.line_alpha;
        if f.real(style.get("S")).as_ref().and_then(Obj::name) == Some("D") || border.len() > 3 {
            s.dash.0 = f.numbers(style.get("D").or(border.get(3))).unwrap_or(vec![3.0]);
            s.dash.0.truncate(DASHES);
        }
        let points = |o: Option<&Obj>| -> Vec<Pt> { f.numbers(o).unwrap_or_default().chunks_exact(2).map(|p| pt(p[0], p[1])).collect() };
        let through = |p: &[Pt], close: bool| {
            Path(p.iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(*p) } else { Seg::Line(*p) }).chain(close.then_some(Seg::Close)).collect())
        };
        match &kind[..] {
            "Highlight" | "Underline" | "StrikeOut" | "Squiggly" => {
                let quads = points(d.get("QuadPoints"));
                for q in quads.chunks_exact(4) {
                    // Above from left to right, then below.
                    let [a, b, c, e] = [q[0], q[1], q[2], q[3]];
                    if kind == "Highlight" {
                        s.blend = Blend::Multiply;
                        self.fill(&s, &mut through(&[a, b, e, c], true).flatten(&s.m), false);
                        continue;
                    }
                    let high = (a.x - c.x).hypot(a.y - c.y);
                    let up = |p: Pt, q: Pt, k: f32| pt(p.x + (q.x - p.x) * k, p.y + (q.y - p.y) * k);
                    s.width = (high / 16.0).max(0.5);
                    let path = match &kind[..] {
                        "StrikeOut" => through(&[up(c, a, 0.45), up(e, b, 0.45)], false),
                        "Underline" => through(&[up(c, a, 0.08), up(e, b, 0.08)], false),
                        _ => {
                            let n = ((e.x - c.x).hypot(e.y - c.y) / high.max(1.0) * 8.0).clamp(2.0, 2000.0) as usize;
                            let one = |i: usize| {
                                let (lo, hi) = (up(c, e, i as f32 / n as f32), up(a, b, i as f32 / n as f32));
                                up(lo, hi, if i % 2 == 0 { 0.04 } else { 0.14 })
                            };
                            through(&(0..=n).map(one).collect::<Vec<_>>(), false)
                        }
                    };
                    self.stroke(&s, &path);
                }
            }
            "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" | "Ink" => {
                let mut path = Path::default();
                match &kind[..] {
                    "Ink" => {
                        for l in f.list(d.get("InkList")).unwrap_or_default() {
                            path.0.extend(through(&points(Some(&l)), false).0);
                        }
                    }
                    "Line" => path = through(&points(d.get("L")), false),
                    "Polygon" | "PolyLine" => path = through(&points(d.get("Vertices")), kind == "Polygon"),
                    _ => {
                        let Some(Ok(r)) = f.numbers(d.get("Rect")).map(<[f32; 4]>::try_from) else { return };
                        let less = f.numbers(d.get("RD")).and_then(|r| r.try_into().ok()).unwrap_or([0.0f32; 4]);
                        let half = s.width / 2.0;
                        let (x, y) = (r[0].min(r[2]) + less[0] + half, r[1].min(r[3]) + less[1] + half);
                        let (w, h) = ((r[2] - r[0]).abs() - less[0] - less[2] - s.width, (r[3] - r[1]).abs() - less[1] - less[3] - s.width);
                        if w <= 0.0 || h <= 0.0 {
                            return;
                        }
                        let round = if kind == "Circle" { (w / 2.0, h / 2.0) } else { (0.0, 0.0) };
                        path = Path::rect(x, y, w, h, round.0, round.1);
                    }
                }
                if inside.is_some() && matches!(&kind[..], "Square" | "Circle" | "Polygon") {
                    self.fill(&s, &mut path.flatten(&s.m), false);
                }
                if s.width > 0.0 {
                    self.stroke(&s, &path);
                }
            }
            _ => {}
        }
    }

    /// Set what a list of settings says.
    fn set(&mut self, d: &Dict, s: &mut State, r: &Run) {
        let f = &self.doc.file;
        for (k, o) in &d.0 {
            let n = f.number(Some(o));
            match (&k[..], n) {
                ("LW", Some(n)) => s.width = n,
                ("LC", Some(n)) => caps(&mut s.how, n),
                ("LJ", Some(n)) => joins(&mut s.how, n),
                ("ML", Some(n)) => s.how.miter = n,
                ("CA", Some(n)) => s.line_alpha = n,
                ("ca", Some(n)) => s.fill_alpha = n,
                ("D", _) => {
                    let v = f.list(Some(o)).unwrap_or_default();
                    s.dash = (f.numbers(v.first()).unwrap_or_default(), f.number(v.get(1)).unwrap_or(0.0));
                    s.dash.0.truncate(DASHES);
                }
                ("BM", _) => {
                    s.blend = match f.real(Some(o)) {
                        Some(Obj::Name(n)) => Blend::named(&n),
                        Some(Obj::List(v)) => v.first().and_then(Obj::name).map_or(Blend::Normal, Blend::named),
                        _ => Blend::Normal,
                    }
                }
                ("SMask", _) => s.soft = f.dict(Some(o)).and_then(|d| self.soft(&d, s, r)),
                ("Font", _) => {
                    let v = f.list(Some(o)).unwrap_or_default();
                    if let (Some(Obj::Ref(id)), Some(d)) = (v.first(), f.dict(v.first())) {
                        s.text.face = Some(self.doc.face(*id, &d));
                        s.text.size = f.number(v.get(1)).unwrap_or(s.text.size);
                    }
                }
                _ => {}
            }
        }
    }

    /// The colour, or pattern, that these numbers and names mean.
    fn choose(&mut self, i: &mut Ink, v: &[Obj], s: &State, r: &Run) {
        let f = &self.doc.file;
        let n: Vec<f32> = v.iter().filter_map(Obj::number).collect();
        (i.pattern, i.shade) = (None, None);
        let Some(Obj::Name(name)) = v.last() else {
            i.color = i.space.color(&n);
            return;
        };
        i.color = match &*i.space {
            Space::Pattern(Some(s)) => s.color(&n),
            _ => 0xff00_0000,
        };
        let o = r.with.get(f, "Pattern", name);
        let Some(d) = f.dict(o.as_ref()) else { return };
        let m = r.base.then(&matrix(f.numbers(d.get("Matrix"))));
        if f.number(d.get("PatternType")) == Some(2.0) {
            i.shade = Shade::read(f, d.get("Shading"), &r.with, &m, &s.area, self.over).map(Rc::new);
            return;
        }
        let (Some(Obj::Ref(id)), Some(Ok(b))) = (o, f.numbers(d.get("BBox")).map(<[f32; 4]>::try_from)) else { return };
        let step = |k: &str, own: f32| f.number(d.get(k)).filter(|s| s.abs() > 1e-3).unwrap_or(own.max(1e-3)).abs();
        let b = [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])];
        i.pattern = Some(Rc::new(Tiles {
            id,
            m,
            bounds: b,
            step: (step("XStep", b[2] - b[0]), step("YStep", b[3] - b[1])),
            bare: f.number(d.get("PaintType")) == Some(2.0),
            with: Rc::new(With::new(f.dict(d.get("Resources")).unwrap_or_default())),
        }));
    }

    fn run(&mut self, b: &[u8], r: &Run, mut s: State) {
        let doc = self.doc;
        let f = &doc.file;
        let mut kept: Vec<State> = Vec::new();
        let mut v: Vec<Obj> = Vec::new();
        let mut path = Path::default();
        let mut now = pt(0.0, 0.0);
        // Rule for a clip that is to come with the next painting.
        let mut cut: Option<bool> = None;
        // Where a text goes on, and where its line began.
        let (mut tm, mut tl) = (Matrix::IDENTITY, Matrix::IDENTITY);
        let mut cutting = Cutting::default();
        let mut bare = r.bare;
        // Which of the marked parts are not to be seen.
        let mut marks: Vec<bool> = Vec::new();
        let mut hides = 0usize;
        let mut rd = Reader::new(b);
        let device = [Rc::new(Space::Gray), Rc::new(Space::Rgb), Rc::new(Space::Cmyk)];
        while let Some(o) = rd.next(false, 0) {
            let Obj::Word(w) = &o else {
                if v.len() < 600 {
                    v.push(o);
                }
                continue;
            };
            if self.stop() {
                return;
            }
            path.0.truncate(PIECES);
            let n = |i: usize| v.get(i).and_then(Obj::number).unwrap_or(0.0);
            let seen = hides == 0 && !s.area.empty();
            match w.as_str() {
                "true" | "false" | "null" => {
                    v.push(o);
                    continue;
                }
                "q" => {
                    if kept.len() < 500 {
                        kept.push(s.clone());
                    }
                }
                "Q" => {
                    if let Some(k) = kept.pop() {
                        s = k;
                    }
                }
                "cm" => s.m = s.m.then(&Matrix([n(0), n(1), n(2), n(3), n(4), n(5)])),
                "w" => s.width = n(0),
                "J" => caps(&mut s.how, n(0)),
                "j" => joins(&mut s.how, n(0)),
                "M" => s.how.miter = n(0),
                "d" => s.dash = (v.first().map_or(&[][..], Obj::list).iter().filter_map(Obj::number).take(DASHES).collect(), n(1)),
                "gs" => {
                    if let Some(d) = v.first().and_then(Obj::name).and_then(|n| f.dict(r.with.get(f, "ExtGState", n).as_ref())) {
                        self.set(&d, &mut s, r);
                    }
                }

                // Outlines
                "m" => {
                    now = pt(n(0), n(1));
                    path.0.push(Seg::Move(now));
                }
                "l" => {
                    now = pt(n(0), n(1));
                    path.0.push(if path.0.is_empty() { Seg::Move(now) } else { Seg::Line(now) });
                }
                "c" => {
                    now = pt(n(4), n(5));
                    path.0.push(Seg::Cubic(pt(n(0), n(1)), pt(n(2), n(3)), now));
                }
                "v" => {
                    let a = now;
                    now = pt(n(2), n(3));
                    path.0.push(Seg::Cubic(a, pt(n(0), n(1)), now));
                }
                "y" => {
                    now = pt(n(2), n(3));
                    path.0.push(Seg::Cubic(pt(n(0), n(1)), now, now));
                }
                "h" => {
                    if let Some(Seg::Move(p)) = path.0.iter().rfind(|s| matches!(s, Seg::Move(_))) {
                        now = *p;
                    }
                    path.0.push(Seg::Close);
                }
                "re" => {
                    path.0.extend(Path::rect(n(0), n(1), n(2), n(3), 0.0, 0.0).0);
                    now = pt(n(0), n(1));
                }
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                    if matches!(&w[..], "s" | "b" | "b*") {
                        path.0.push(Seg::Close);
                    }
                    if !path.0.is_empty() {
                        if seen && matches!(&w[..], "f" | "F" | "f*" | "B" | "B*" | "b" | "b*") {
                            self.fill(&s, &mut path.flatten(&s.m), w.ends_with('*'));
                        }
                        if seen && matches!(&w[..], "S" | "s" | "B" | "B*" | "b" | "b*") {
                            self.stroke(&s, &path);
                        }
                        if let Some(even_odd) = cut {
                            s.cut(&path.flatten(&s.m), even_odd);
                        }
                    }
                    cut = None;
                    path.0.clear();
                }
                "W" => cut = Some(false),
                "W*" => cut = Some(true),

                // Colours
                "g" | "rg" | "k" | "G" | "RG" | "K" if !bare => {
                    let space = device[match w.len() {
                        2 => 1,
                        _ if w.eq_ignore_ascii_case("k") => 2,
                        _ => 0,
                    }]
                    .clone();
                    let c: Vec<f32> = v.iter().filter_map(Obj::number).collect();
                    let ink = Ink { color: space.color(&c), space, pattern: None, shade: None };
                    *(if w.as_bytes()[0].is_ascii_lowercase() { &mut s.fill } else { &mut s.line }) = ink;
                }
                "cs" | "CS" if !bare => {
                    if let Some(space) = r.with.space(f, v.first()) {
                        let ink = Ink { color: space.color(&space.first()), space, pattern: None, shade: None };
                        *(if w == "cs" { &mut s.fill } else { &mut s.line }) = ink;
                    }
                }
                "sc" | "scn" if !bare => {
                    let mut i = s.fill.clone();
                    self.choose(&mut i, &v, &s, r);
                    s.fill = i;
                }
                "SC" | "SCN" if !bare => {
                    let mut i = s.line.clone();
                    self.choose(&mut i, &v, &s, r);
                    s.line = i;
                }
                "sh" if seen => {
                    let o = v.first().and_then(Obj::name).and_then(|n| r.with.get(f, "Shading", n));
                    if let Some(sh) = Shade::read(f, o.as_ref(), &r.with, &s.m, &s.area, self.over) {
                        let all = Cover::all(&s.area);
                        self.paint(&s, &all, &Paint::Shade(Rc::new(sh.bare())), s.fill_alpha);
                    }
                }

                // Pictures, and pages within the page
                "Do" if seen => {
                    let o = v.first().and_then(Obj::name).and_then(|n| r.with.get(f, "XObject", n));
                    if let Some(Obj::Ref(id)) = o
                        && let Some(p) = f.packed(id)
                        && !self.hidden(p.dict.get("OC"))
                    {
                        if f.real(p.dict.get("Subtype")).as_ref().and_then(Obj::name) == Some("Form") {
                            self.form(id, &p.dict, &s, r, bare);
                        } else if let Some(i) = Image::read(f, &p.dict, p.data, p.filters, &r.with) {
                            self.picture(&i, &s, r);
                        }
                    }
                }
                "BI" => {
                    let i = self.inline(&mut rd, r);
                    if let Some(i) = i.filter(|_| seen) {
                        self.picture(&i, &s, r);
                    }
                }

                // Text
                "BT" => (tm, tl) = (Matrix::IDENTITY, Matrix::IDENTITY),
                "ET" => {
                    if !cutting.polys.is_empty() {
                        s.cut(&std::mem::take(&mut cutting).polys, false);
                    }
                }
                "Tc" => s.text.apart = n(0),
                "Tw" => s.text.words = n(0),
                "Tz" => s.text.wide = n(0) / 100.0,
                "TL" => s.text.lead = n(0),
                "Ts" => s.text.rise = n(0),
                "Tr" => s.text.mode = n(0) as i32,
                "Tf" => {
                    if let Some(o) = v.first().and_then(Obj::name).and_then(|n| r.with.get(f, "Font", n)) {
                        let id = if let Obj::Ref(id) = o { id } else { 0 };
                        s.text.face = f.dict(Some(&o)).map(|d| doc.face(id, &d));
                    }
                    s.text.size = n(1);
                }
                "Td" | "TD" | "T*" => {
                    if w == "TD" {
                        s.text.lead = -n(1);
                    }
                    tl = tl.then(&if w == "T*" { Matrix::translate(0.0, -s.text.lead) } else { Matrix::translate(n(0), n(1)) });
                    tm = tl;
                }
                "Tm" => {
                    tl = Matrix([n(0), n(1), n(2), n(3), n(4), n(5)]);
                    tm = tl;
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    if w == "\"" {
                        (s.text.words, s.text.apart) = (n(0), n(1));
                    }
                    if w == "'" || w == "\"" {
                        tl = tl.then(&Matrix::translate(0.0, -s.text.lead));
                        tm = tl;
                    }
                    let parts = match v.last() {
                        Some(Obj::List(l)) => &l[..],
                        Some(t) => std::slice::from_ref(t),
                        None => &[],
                    };
                    self.write(parts, &s, r, &mut tm, seen, &mut cutting);
                }
                "d1" => bare = true,

                "BDC" | "BMC" => {
                    let off = w == "BDC"
                        && v.first().and_then(Obj::name) == Some("OC")
                        && v.get(1).and_then(Obj::name).is_some_and(|n| self.hidden(r.with.get(f, "Properties", n).as_ref()));
                    marks.push(off);
                    hides += off as usize;
                }
                "EMC" => hides -= marks.pop().unwrap_or(false) as usize,
                _ => {}
            }
            v.clear();
        }
    }

    /// A picture that is written into the page.
    fn inline<'b>(&mut self, rd: &mut Reader<'b>, r: &Run) -> Option<Image<'b>>
    where
        'a: 'b,
    {
        let f = &self.doc.file;
        let mut d = Dict::default();
        loop {
            match rd.next(false, 0)? {
                Obj::Name(k) => d.0.push((k, rd.next(false, 0)?)),
                Obj::Word(w) if w == "ID" => break,
                _ => {}
            }
        }
        let from = rd.at + 1;
        let b = rd.b;
        // It ends where a word says so, and what follows is no part of it.
        let ends = |i: usize| {
            b[i..].starts_with(b"EI")
                && b.get(i + 2).is_none_or(|c| is_space(*c))
                && b[i + 2..].iter().take(12).all(|c| (32..127).contains(c) || matches!(c, 9 | 10 | 13))
        };
        let filters: Vec<Filter> = f.filters(&d);
        let get = |a: &str, b: &str| f.number(d.get(a).or(d.get(b))).unwrap_or(1.0) as usize;
        let mut at = from;
        if filters.is_empty() {
            // How long it is can be told.
            let n = r.with.space(f, d.get("ColorSpace").or(d.get("CS"))).map_or(1, |s| s.n());
            at += (get("Width", "W").saturating_mul(n).saturating_mul(get("BitsPerComponent", "BPC"))).div_ceil(8).saturating_mul(get("Height", "H"));
            if at > b.len() {
                at = from;
            }
        }
        while at < b.len() && !ends(at) {
            at += 1;
        }
        rd.at = (at + 2).min(b.len());
        let file: &engine::files::pdf::File<'b> = f;
        Image::read(file, &d, Cow::Borrowed(b.get(from..at)?), filters, &r.with)
    }

    fn write(&mut self, parts: &[Obj], s: &State, r: &Run, tm: &mut Matrix, seen: bool, cutting: &mut Cutting) {
        let doc = self.doc;
        let t = &s.text;
        let Some(face) = t.face.clone() else { return };
        let mut letters = Vec::new();
        let up = face.borrow().upright;
        for o in parts {
            let text = match o {
                Obj::Text(b) => b.get(..1 << 16).unwrap_or(b),
                Obj::Number(n) => {
                    let d = -*n as f32 / 1000.0 * t.size;
                    *tm = tm.then(&if up { Matrix::translate(0.0, d) } else { Matrix::translate(d * t.wide, 0.0) });
                    continue;
                }
                _ => continue,
            };
            face.borrow_mut().letters(text, &doc.library, &mut letters);
            for l in &letters {
                if self.stop() {
                    return;
                }
                let m = s.m.then(tm).then(&Matrix([t.size * t.wide, 0.0, 0.0, t.size, 0.0, t.rise]));
                if seen && t.mode != 3 {
                    let page = face.borrow().page(l.code);
                    if let Some(id) = page {
                        self.drawn(&face, id, s, r, &m);
                    } else if let Some(g) = l.glyph {
                        let (p, own) = face.borrow().path(g);
                        let mut m = m.then(&Matrix::scale(l.stretch, 1.0)).then(&own);
                        if up {
                            m = s.m.then(tm).then(&Matrix([t.size, 0.0, 0.0, t.size, -l.width / 2.0 * t.size, -0.88 * t.size + t.rise])).then(&own);
                        }
                        self.glyph(s, &p, &m, cutting);
                    }
                }
                let more = t.apart + if l.blank { t.words } else { 0.0 };
                *tm = tm.then(&if up { Matrix::translate(0.0, -t.size + more) } else { Matrix::translate((l.width * t.size + more) * t.wide, 0.0) });
            }
            if self.gone {
                return;
            }
        }
    }

    fn glyph(&mut self, s: &State, p: &Path, m: &Matrix, cutting: &mut Cutting) {
        let mode = s.text.mode;
        if p.0.is_empty() || !m.0.iter().all(|v| v.is_finite()) {
            return;
        }
        let polys = p.flatten(m);
        if matches!(mode, 0 | 2 | 4 | 6) {
            let c = cover(&polys, false, &s.area);
            if c.w > 0 && c.h > 0 {
                let with = self.ink(&s.fill, &s.area.and(&area_of(&c)));
                self.paint(s, &c, &with, s.fill_alpha);
            }
        }
        if matches!(mode, 1 | 2 | 5 | 6) {
            // The width goes by the page, not by the letter.
            let k = s.m.size() / m.size().max(1e-9);
            let own = State { width: s.width * k, dash: (s.dash.0.iter().map(|d| d * k).collect(), s.dash.1 * k), ..s.clone() };
            let c = cover(&lines(&own, p, m), false, &s.area);
            let with = self.ink(&s.line, &s.area.and(&area_of(&c)));
            self.paint(s, &c, &with, s.line_alpha);
        }
        if mode >= 4 {
            let points: usize = polys.iter().map(|p| p.pts.len() + 4).sum();
            if cutting.room.more(points * size_of::<Pt>()).is_some() {
                cutting.polys.extend(polys);
            }
        }
    }

    /// A letter that is a small page.
    fn drawn(&mut self, face: &OneFace, id: u32, s: &State, r: &Run, m: &Matrix) {
        if self.inside.len() > 6 || self.inside.contains(&id) {
            return;
        }
        let Some((_, b)) = self.doc.file.stream(id) else { return };
        let Some(_room) = Room::of(b.len()) else { return };
        let (own, with) = {
            let face = face.borrow();
            let Some(d) = &face.drawn else { return };
            (d.matrix, d.with.clone().unwrap_or_else(|| r.with.clone()))
        };
        let mut s = s.clone();
        s.m = m.then(&own);
        s.line = s.fill.clone();
        (s.width, s.how, s.dash) = (1.0, Stroke { miter: 10.0, ..Stroke::PLAIN }, (Vec::new(), 0.0));
        self.inside.push(id);
        self.run(&b, &Run { with, base: s.m, bare: r.bare }, s);
        self.inside.pop();
    }
}

fn caps(h: &mut Stroke, n: f32) {
    (h.round_cap, h.square_cap) = (n == 1.0, n == 2.0);
}

fn joins(h: &mut Stroke, n: f32) {
    (h.round_join, h.bevel_join) = (n == 1.0, n == 2.0);
}

/// Between the pixels, with those at the edge going on beyond it.
fn near(p: &Picture, x: f32, y: f32) -> u32 {
    let get = |x: i32, y: i32| p.px[y.clamp(0, p.h as i32 - 1) as usize * p.w + x.clamp(0, p.w as i32 - 1) as usize];
    let (fx, fy) = (x.floor(), y.floor());
    let (kx, ky) = (((x - fx) * 256.0) as u32, ((y - fy) * 256.0) as u32);
    let (x, y) = (fx as i32, fy as i32);
    let mix = |a: u32, b: u32, k: u32| {
        let one = |a: u32, b: u32| ((a & 0xff00ff) * (256 - k) + (b & 0xff00ff) * k + 0x800080) >> 8 & 0xff00ff;
        one(a, b) | one(a >> 8, b >> 8) << 8
    };
    mix(mix(get(x, y), get(x + 1, y), kx), mix(get(x, y + 1), get(x + 1, y + 1), kx), ky)
}

/// The outline of a line, as wide as it is to be.
fn lines(s: &State, path: &Path, m: &Matrix) -> Vec<Poly> {
    let k = m.size();
    let [a, b, c, d, ..] = m.0;
    if k == 0.0 || !k.is_finite() {
        return Vec::new();
    }
    let wide = (s.width * k).max(THIN);
    let dash = |p: Vec<Poly>| if s.dash.0.iter().any(|d| *d > 0.0) { dashed(p, &s.dash.0, s.dash.1, k) } else { p };
    if (a.abs() - d.abs()).abs() < k * 0.01 && (b.abs() - c.abs()).abs() < k * 0.01 {
        let mut p = path.flatten(m);
        // Straight ones look best when they fill whole pixels.
        for p in p.iter_mut().filter(|p| p.pts.len() == 2 || rect(&p.pts).is_some()) {
            let odd = (wide.round().max(1.0) as i32 % 2) as f32 / 2.0;
            let snap = |v: f32| (v - odd).round() + odd;
            let (x, y) = (p.pts[0].x == p.pts[1].x, p.pts[0].y == p.pts[1].y);
            if p.pts.len() > 2 {
                p.pts.iter_mut().for_each(|q| *q = pt(snap(q.x), snap(q.y)));
            } else if x && !y {
                p.pts.iter_mut().for_each(|q| q.x = snap(q.x));
            } else if y && !x {
                p.pts.iter_mut().for_each(|q| q.y = snap(q.y));
            }
        }
        return outline(&dash(p), wide, s.how);
    }
    // Drawn round, then pulled out of shape with everything else.
    let mut p = outline(&dash(path.flatten(&Matrix::scale(k, k))), wide, s.how);
    let m = m.then(&Matrix::scale(1.0 / k, 1.0 / k));
    p.iter_mut().flat_map(|p| &mut p.pts).for_each(|q| *q = m.apply(*q));
    p
}
