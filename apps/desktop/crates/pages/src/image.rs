//! Pictures in a document, made in the size in which they are seen.

use crate::color::{Space, solid};
use crate::jpx::Jpx;
use crate::room::Room;
use crate::{With, ccitt, jbig2};
use engine::files::pdf::{Dict, File, Filter, Obj, pour, unpack};
use paint::path::Matrix;
use paint::shrink::{Ask, Shrink};
use paint::source::Source;
use paint::{Picture, jpeg};
use std::borrow::Cow;
use std::rc::Rc;

/// The most bytes that a picture has before it is read.
const MOST: usize = 64 << 20;

pub struct Image<'a> {
    pub w: usize,
    pub h: usize,
    /// Only tells where a colour goes.
    pub stencil: bool,
    bits: usize,
    space: Option<Rc<Space>>,
    decode: Option<Vec<f32>>,
    smooth: bool,
    /// Another picture that tells how much of this one is there.
    soft: Option<u32>,
    /// Colours that are not there.
    key: Vec<u32>,
    data: Cow<'a, [u8]>,
    filters: Vec<Filter>,
    /// It tells itself how much of it is there.
    within: bool,
}

/// Turns the numbers of a row into colours.
struct Turn {
    n: usize,
    bits: usize,
    space: Rc<Space>,
    decode: Vec<f32>,
    key: Vec<u32>,
    /// For one number, all there can be.
    all: Vec<u32>,
    plain: bool,
    last: (Vec<u32>, u32),
    values: Vec<f32>,
}

impl Turn {
    fn new(space: Rc<Space>, bits: usize, decode: Option<&Vec<f32>>, key: &[u32]) -> Turn {
        let n = space.n().max(1);
        let usual = space.range(bits);
        let decode = decode.filter(|d| d.len() >= n * 2).cloned();
        let plain = matches!(&*space, Space::Rgb) && bits == 8 && key.is_empty() && decode.as_ref().is_none_or(|d| d[..6] == usual[..]);
        let mut t = Turn { n, bits, space, decode: decode.unwrap_or(usual), key: key.to_vec(), all: Vec::new(), plain, last: (Vec::new(), 0), values: Vec::new() };
        if n == 1 && bits <= 8 {
            t.all = (0..1u32 << bits).map(|v| t.color(&[v])).collect();
        }
        t
    }

    fn color(&mut self, raw: &[u32]) -> u32 {
        if self.key.len() >= self.n * 2 && raw.iter().zip(self.key.chunks_exact(2)).all(|(v, k)| (k[0]..=k[1]).contains(v)) {
            return 0;
        }
        let most = ((1u64 << self.bits) - 1) as f32;
        self.values.clear();
        self.values.extend(raw.iter().zip(self.decode.chunks_exact(2)).map(|(v, d)| d[0] + *v as f32 * (d[1] - d[0]) / most));
        self.space.color(&self.values)
    }

    fn again(&mut self, raw: &[u32]) -> u32 {
        if self.last.0 != raw {
            let c = self.color(raw);
            self.last = (raw.to_vec(), c);
        }
        self.last.1
    }

    /// The colours from one column to another.
    fn row(&mut self, b: &[u8], x0: usize, x1: usize, out: &mut [u32]) {
        let get = |i: usize| b.get(i).copied().unwrap_or(0) as u32;
        if self.plain {
            for (x, o) in (x0..x1).zip(&mut out[x0..x1]) {
                *o = 0xff00_0000 | get(x * 3) << 16 | get(x * 3 + 1) << 8 | get(x * 3 + 2);
            }
            return;
        }
        let (n, bits) = (self.n, self.bits);
        let one = |i: usize| match bits {
            8 => get(i),
            16 => get(i * 2) << 8 | get(i * 2 + 1),
            _ => get(i * bits / 8) >> (8 - bits - i * bits % 8) & ((1 << bits) - 1),
        };
        if !self.all.is_empty() {
            (x0..x1).for_each(|x| out[x] = self.all[one(x) as usize]);
            return;
        }
        let mut raw = [0u32; 32];
        for x in x0..x1 {
            (0..n).for_each(|k| raw[k] = one(x * n + k));
            out[x] = self.again(&raw[..n]);
        }
    }
}

/// Takes the rows, and makes them smaller or larger.
enum Out {
    Soft(Shrink),
    /// So much larger that each of its pixels is to be seen as one.
    Hard {
        out: Picture,
        part: [f32; 4],
        w: usize,
        h: usize,
    },
}

impl Out {
    fn new(w: usize, h: usize, ask: &Ask, smooth: bool) -> Out {
        let part = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let (ow, oh) = ask.size(w, h);
        let large = |o: usize, a: f32, b: f32, n: usize| o as f32 >= (b - a) * n as f32 * 4.0;
        if !smooth && (large(ow, part[0], part[2], w) || large(oh, part[1], part[3], h)) {
            return Out::Hard { out: Picture::new(ow, oh), part, w, h };
        }
        Out::Soft(Shrink::new(w, h, ask))
    }

    fn row(&mut self, j: usize, px: &[u32]) {
        match self {
            Out::Soft(s) => s.row(j, px),
            Out::Hard { out, part: p, w, h } => {
                let from = |i: usize, to: usize, a: f32, b: f32, n: usize| (((a + (i as f32 + 0.5) / to as f32 * (b - a)) * n as f32).max(0.0) as usize).min(n - 1);
                // The rows that show this one.
                let k = out.h as f32 / ((p[3] - p[1]) * *h as f32);
                let (lo, hi) = ((j as f32 - p[1] * *h as f32) * k - 2.0, (j as f32 + 1.0 - p[1] * *h as f32) * k + 2.0);
                for y in lo.max(0.0) as usize..(hi.max(0.0) as usize).min(out.h) {
                    if from(y, out.h, p[1], p[3], *h) == j {
                        let ow = out.w;
                        (0..ow).for_each(|x| out.px[y * ow + x] = px[from(x, ow, p[0], p[2], *w)]);
                    }
                }
            }
        }
    }

    fn finish(self) -> Picture {
        match self {
            Out::Soft(s) => s.finish(),
            Out::Hard { out, .. } => out,
        }
    }
}

/// Black and white that is far larger than it will be seen: only how many
/// there are of each is counted, in fields of `k` pixels.
struct Fields {
    k: (usize, usize),
    w: usize,
    /// Of all of the picture, which the fields may reach beyond.
    all: (usize, usize),
    ones: Vec<u32>,
    colors: [u32; 2],
    px: Vec<u32>,
}

impl Fields {
    /// Also what is to be asked for instead, and which rows count.
    fn new(w: usize, h: usize, ask: &Ask, colors: [u32; 2]) -> Option<(Fields, Shrink, (usize, usize))> {
        let p = ask.part?;
        // Four of them for each pixel that is seen are fine enough.
        let kx = ((p[2] - p[0]) * w as f32 / ask.w as f32 / 32.0) as usize * 8;
        let ky = (((p[3] - p[1]) * h as f32 / ask.h as f32 / 4.0) as usize).max(1);
        if kx == 0 {
            return None;
        }
        let (nw, nh) = (w.div_ceil(kx), h.div_ceil(ky));
        let (rx, ry) = (w as f32 / (nw * kx) as f32, h as f32 / (nh * ky) as f32);
        let ask = Ask { part: Some([p[0] * rx, p[1] * ry, p[2] * rx, p[3] * ry]), ..*ask };
        let (_, _, y0, y1) = ask.reach(nw, nh);
        Some((Fields { k: (kx, ky), w: nw, all: (w, h), ones: vec![0; nw], colors, px: vec![0; nw] }, Shrink::new(nw, nh, &ask), (y0 * ky, (y1 * ky).min(h))))
    }

    fn row(&mut self, j: usize, b: &[u8], out: &mut Shrink) {
        let (w, h) = self.all;
        let b = &b[..b.len().min(w.div_ceil(8))];
        for (n, b) in self.ones.iter_mut().zip(b.chunks(self.k.0 / 8)) {
            *n += b.iter().map(|b| b.count_ones()).sum::<u32>();
        }
        // What is after the last pixel is none.
        if w % 8 > 0 && b.len() == w.div_ceil(8) {
            self.ones[self.w - 1] -= (b[w / 8] & 0xff >> (w % 8)).count_ones();
        }
        let rows = j % self.k.1 + 1;
        if rows < self.k.1 && j + 1 < h {
            return;
        }
        for (i, (n, o)) in self.ones.iter_mut().zip(&mut self.px).enumerate() {
            let share = std::mem::take(n) as f32 / (self.k.0.min(w - i * self.k.0) * rows) as f32;
            let one = |s: u32| {
                let (a, b) = ((self.colors[0] >> s & 255) as f32, (self.colors[1] >> s & 255) as f32);
                ((a + (b - a) * share + 0.5) as u32) << s
            };
            *o = one(0) | one(8) | one(16) | one(24);
        }
        out.row(j / self.k.1, &self.px);
    }
}

/// How many numbers a pixel of a JPEG has.
fn count(d: &[u8]) -> Option<usize> {
    let mut i = 2;
    loop {
        while *d.get(i)? != 0xff || matches!(d.get(i + 1)?, 0xff | 0) {
            i += 1;
        }
        let m = d[i + 1];
        if matches!(m, 0xc0..=0xcf) && !matches!(m, 0xc4 | 0xc8 | 0xcc) {
            return d.get(i + 9).map(|n| *n as usize);
        }
        i += 2 + if matches!(m, 0xd0..=0xd8 | 1) { 0 } else { u16::from_be_bytes([*d.get(i + 2)?, *d.get(i + 3)?]) as usize };
    }
}

fn usual(n: usize) -> Rc<Space> {
    Rc::new(match n {
        1 | 2 => Space::Gray,
        3 => Space::Rgb,
        _ => Space::Cmyk,
    })
}

impl<'a> Image<'a> {
    pub fn read(f: &File<'a>, d: &Dict, data: Cow<'a, [u8]>, mut filters: Vec<Filter>, with: &With) -> Option<Image<'a>> {
        // What several pictures share is kept apart from them.
        for v in filters.iter_mut().flat_map(|l| &mut l.with.0) {
            match (&v.0[..], &v.1) {
                ("JBIG2Globals", Obj::Ref(id)) => v.1 = Obj::Text(f.stream(*id).map(|s| s.1).unwrap_or_default()),
                (_, o @ Obj::Ref(_)) => v.1 = f.real(Some(o)).unwrap_or(Obj::Number(0.0)),
                _ => {}
            }
        }
        let get = |a: &str, b: &str| d.get(a).or(d.get(b));
        let whole = |a: &str, b: &str| f.number(get(a, b)).map(|n| n as usize);
        let yes = |a: &str, b: &str| f.real(get(a, b)) == Some(Obj::Word("true".into()));
        let drawn = filters.last().map_or("", |l| &l.name);
        let stencil = yes("ImageMask", "IM");
        let (mut w, mut h) = (whole("Width", "W").unwrap_or(0), whole("Height", "H").unwrap_or(0));
        if drawn == "JPXDecode" && (w == 0 || h == 0) {
            (w, h) = Jpx::open(&data).map(|j| (j.w, j.h))?;
        }
        if w == 0 || h == 0 || w > 1 << 20 || h > 1 << 20 || w * h > 1 << 30 {
            return None;
        }
        let one = stencil || matches!(drawn, "CCITTFaxDecode" | "CCF" | "JBIG2Decode");
        let bits = if one { 1 } else { whole("BitsPerComponent", "BPC").unwrap_or(8) };
        let mask = f.real(d.get("Mask"));
        let within = f.number(d.get("SMaskInData")).is_some_and(|n| n > 0.0);
        let soft = match (d.get("SMask"), d.get("Mask")) {
            (Some(Obj::Ref(id)), _) => Some(*id),
            (_, Some(Obj::Ref(id))) if !matches!(mask, Some(Obj::List(_))) => Some(*id),
            _ => None,
        };
        Some(Image {
            w,
            h,
            stencil,
            bits: if matches!(bits, 1 | 2 | 4 | 8 | 16) { bits } else { 8 },
            space: with.space(f, get("ColorSpace", "CS")),
            decode: f.numbers(get("Decode", "D")),
            smooth: yes("Interpolate", "I"),
            soft: soft.filter(|_| !stencil && !within),
            key: if let Some(Obj::List(v)) = mask { v.iter().map(|n| f.number(Some(n)).unwrap_or(0.0).max(0.0) as u32).collect() } else { Vec::new() },
            data,
            filters,
            within,
        })
    }

    /// How it is turned, and nothing else, as photos tell it. None if it is
    /// skewed or turned by less than a quarter.
    pub fn turned(m: &Matrix) -> Option<u32> {
        let [a, b, c, d, ..] = m.0;
        let small = |v: f32, n: f32| v.abs() < 0.5 || v.abs() < n.abs() * 1e-4;
        if small(b, a) && small(c, d) && (a.abs() + d.abs() > 1.0 || b.abs() + c.abs() < 0.01) {
            return Some(match (a >= 0.0, d <= 0.0) {
                (true, true) => 1,
                (false, true) => 2,
                (false, false) => 3,
                (true, false) => 4,
            });
        }
        (small(a, b) && small(d, c)).then_some(match (c <= 0.0, b >= 0.0) {
            (true, true) => 5,
            (false, true) => 6,
            (false, false) => 7,
            (true, false) => 8,
        })
    }

    /// Only how much is there counts for a stencil.
    pub fn make(&self, f: &File, ask: &Ask, with: &With, over: &dyn Fn() -> bool) -> Option<Picture> {
        let mut p = self.colors(ask, over)?;
        if let Some(d) = self.soft.and_then(|id| f.packed(id)) {
            let m = Image::read(f, &d.dict, d.data, d.filters, with)?;
            // A picture that is made smaller is as large as it was asked for.
            let ask = Ask { w: p.w, h: p.h, part: Some(ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0])) };
            let _room = Room::list::<u32>(p.px.len())?;
            let k = m.colors(&ask, over)?;
            for (p, k) in p.px.iter_mut().zip(&k.px) {
                *p = crate::layer::less(*p, if m.stencil { k >> 24 } else { k & 255 });
            }
        }
        Some(p)
    }

    fn colors(&self, ask: &Ask, over: &dyn Fn() -> bool) -> Option<Picture> {
        if !ask.sane(self.w, self.h) {
            return None;
        }
        let (data, drawn) = unpack(Cow::Borrowed(&self.data), &self.filters, MOST);
        let mut decode = self.decode.clone();
        let space = if self.stencil {
            Rc::new(Space::List(if decode.take().is_some_and(|d| d.first().is_some_and(|d| *d > 0.5)) { vec![0, 0xff00_0000] } else { vec![0xff00_0000, 0] }))
        } else {
            self.space.clone().unwrap_or_else(|| usual(1))
        };
        let (x0, x1, mut y0, mut y1) = ask.reach(self.w, self.h);
        let mut px = vec![0u32; self.w];
        let mut out = Out::new(self.w, self.h, ask, self.smooth || self.stencil && self.w * self.h > 4096);
        let mut turn = Turn::new(space.clone(), self.bits, decode.as_ref(), &self.key);
        let mut fields = None;
        if let (1, &[a, b]) = (self.bits, &turn.all[..])
            && let Some((f, shrink, rows)) = Fields::new(self.w, self.h, ask, [a, b])
        {
            (fields, out, (y0, y1)) = (Some(f), Out::Soft(shrink), rows);
        }
        // One row after another, of which only the visible ones count.
        let mut j = 0;
        let mut row = |b: &[u8]| {
            if (y0..y1).contains(&j) {
                match (&mut fields, &mut out) {
                    (Some(f), Out::Soft(s)) => f.row(j, b, s),
                    _ => {
                        turn.row(b, x0, x1, &mut px);
                        out.row(j, &px);
                    }
                }
            }
            j += 1;
            j < y1 && (j % 16 != 0 || !over())
        };
        match drawn.map(|d| (&d.name[..], &d.with)) {
            None => {
                let long = (self.w * space.n().max(1) * self.bits).div_ceil(8);
                let mut line: Vec<u8> = Vec::with_capacity(long);
                let mut take = |mut b: &[u8]| {
                    if b.len() >= long && line.is_empty() {
                        while b.len() >= long {
                            if !row(&b[..long]) {
                                return false;
                            }
                            b = &b[long..];
                        }
                    }
                    while !b.is_empty() {
                        let n = (long - line.len()).min(b.len());
                        line.extend_from_slice(&b[..n]);
                        b = &b[n..];
                        if line.len() == long {
                            let more = row(&line);
                            line.clear();
                            if !more {
                                return false;
                            }
                        }
                    }
                    true
                };
                if self.filters.is_empty() {
                    take(&data);
                } else {
                    pour(&self.data, &self.filters, 64 << 20, &mut take);
                }
            }
            Some(("DCTDecode" | "DCT", _)) => {
                let n = count(&data)?;
                let space = if space.n() == n { space } else { usual(n) };
                let mut t = Turn::new(space, 8, decode.as_ref(), &self.key);
                let mut colors = |raw: &[[u8; 4]], to: &mut [u32]| {
                    if t.plain {
                        raw.iter().zip(to).for_each(|(r, o)| *o = 0xff00_0000 | (r[0] as u32) << 16 | (r[1] as u32) << 8 | r[2] as u32);
                    } else if !t.all.is_empty() {
                        raw.iter().zip(to).for_each(|(r, o)| *o = t.all[r[0] as usize]);
                    } else {
                        raw.iter().zip(to).for_each(|(r, o)| *o = t.again(&r.map(|v| v as u32)[..n.min(4)]));
                    }
                };
                return jpeg::parts(&mut Source::of(&data), ask, &mut colors);
            }
            Some(("CCITTFaxDecode" | "CCF", with)) => ccitt::read(&data, with, self.w, self.h, &mut row),
            Some(("JBIG2Decode", with)) => {
                let shared = match with.get("JBIG2Globals") {
                    Some(Obj::Text(t)) => t.clone(),
                    _ => Vec::new(),
                };
                let all = jbig2::read(&shared, &data, self.w, self.h, over)?;
                let long = self.w.div_ceil(8);
                all.chunks_exact(long).all(&mut row);
            }
            Some(("JPXDecode", _)) => return self.jpx(&data, ask, over),
            _ => return None,
        }
        if over() {
            return None;
        }
        Some(out.finish())
    }

    fn jpx(&self, data: &[u8], ask: &Ask, over: &dyn Fn() -> bool) -> Option<Picture> {
        let mut p = Jpx::open(data)?;
        p.fit(ask);
        let n = p.n;
        let mut space = self.space.clone().unwrap_or_else(|| if p.yellow { usual(4) } else { usual(if n > 3 { 3 } else { n }) });
        // One with a list of its own has made colors of it already.
        if space.n() > n || (n > 2 && matches!(&*space, Space::List(_))) {
            space = usual(n.min(3));
        }
        let own = space.n().max(1);
        let list = matches!(&*space, Space::List(_));
        let mut turn = Turn::new(space, 8, self.decode.as_ref().filter(|_| !list), &self.key);
        let mut px = vec![0u32; p.w];
        let mut out = Shrink::new(p.w, p.h, ask);
        let mut line = vec![0u8; p.w * own];
        let (x0, x1, ..) = ask.reach(p.w, p.h);
        p.read(ask, over, &mut |j, r| {
            for (l, r) in line.chunks_exact_mut(own).zip(r.chunks_exact(n)).take(x1).skip(x0) {
                l.copy_from_slice(&r[..own]);
            }
            if list && p.bits < 8 {
                line.iter_mut().for_each(|v| *v >>= 8 - p.bits);
            }
            turn.row(&line, x0, x1, &mut px);
            if self.within && n > own {
                px.iter_mut().zip(r.chunks_exact(n)).for_each(|(p, r)| *p = crate::layer::less(*p, r[own] as u32));
            }
            out.row(j, &px);
        })?;
        Some(out.finish())
    }
}

/// What stands for a picture that cannot be read.
pub fn missing(w: usize, h: usize) -> Picture {
    let c = solid(0.9, 0.9, 0.9);
    Picture { w, h, px: vec![c; w * h] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_look_like_all_of_their_pixels() {
        // Dark at the left and below, and what is after the last pixel is set.
        let (w, h) = (1003, 611);
        let set = |x: usize, y: usize| x >= w || (x > 400 && y < 300 && (x + y) % 3 > 0);
        let colors = [0xff00_0000, 0xffff_ffff];
        for part in [[0.0, 0.0, 1.0, 1.0], [0.3, 0.25, 0.9, 0.8]] {
            let ask = Ask { w: 10, h: 7, part: Some(part) };
            let (mut f, mut few, rows) = Fields::new(w, h, &ask, colors).unwrap();
            assert!(f.k.0 >= 8 && f.k.1 > 1);
            let mut all = Shrink::new(w, h, &ask);
            let (_, _, y0, y1) = ask.reach(w, h);
            for y in 0..h {
                let b: Vec<u8> = (0..w.div_ceil(8)).map(|i| (0..8).fold(0, |b, k| b << 1 | set(i * 8 + k, y) as u8)).collect();
                if (rows.0..rows.1).contains(&y) {
                    f.row(y, &b, &mut few);
                }
                if (y0..y1).contains(&y) {
                    all.row(y, &(0..w).map(|x| colors[set(x, y) as usize]).collect::<Vec<_>>());
                }
            }
            let (a, b) = (few.finish(), all.finish());
            assert!(a.px.iter().zip(&b.px).all(|(a, b)| a >> 24 == 255 && (a & 255).abs_diff(b & 255) < 14), "{:x?} {:x?}", a.px, b.px);
        }
    }
}
