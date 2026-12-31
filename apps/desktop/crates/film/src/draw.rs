//! From a picture as films have it, brightness and colours apart, to one for the screen.

use paint::shrink::Ask;
use paint::{Picture, picture};

use crate::avc::{Look, Pic};

/// What every pixel is made of in one direction, in parts of `ONE`.
struct Mix {
    /// The first one it is made of, and where its parts begin.
    from: Vec<(u32, u32)>,
    parts: Vec<u16>,
}

const ONE: f64 = 256.0;

impl Mix {
    /// From `a` to `b`, in pixels of what there is.
    fn new(size: usize, a: f64, b: f64, to: usize) -> Mix {
        let ratio = (b - a) / to as f64;
        let reach = ratio.max(1.0);
        let mut m = Mix { from: Vec::with_capacity(to + 1), parts: Vec::new() };
        let mut now: Vec<f64> = Vec::new();
        for i in 0..to {
            let c = a + (i as f64 + 0.5) * ratio;
            let lo = ((c - reach).floor().max(0.0) as usize).min(size - 1);
            let hi = ((c + reach).ceil().max(0.0) as usize).clamp(lo + 1, size);
            now.clear();
            now.extend((lo..hi).map(|j| (1.0 - ((j as f64 + 0.5 - c) / reach).abs()).max(0.0)));
            let sum: f64 = now.iter().sum();
            let begin = m.parts.len();
            let mut left = ONE as u16;
            for v in &now {
                let part = ((v / sum.max(1e-9) * ONE).round() as u16).min(left);
                m.parts.push(part);
                left -= part;
            }
            // What was lost by rounding goes to the largest.
            if let Some(most) = m.parts[begin..].iter_mut().max() {
                *most += left;
            }
            let none = m.parts[begin..].iter().take_while(|p| **p == 0).count();
            m.parts.drain(begin..begin + none);
            while m.parts.last() == Some(&0) {
                m.parts.pop();
            }
            m.from.push(((lo + none) as u32, begin as u32));
        }
        m.from.push((0, m.parts.len() as u32));
        m
    }

    /// The same number of parts for each, so that they can be taken in fixed steps.
    fn even(&mut self, size: usize) -> usize {
        let to = self.from.len() - 1;
        let n = (0..to).map(|i| self.of(i).1.len()).max().unwrap_or(1).next_multiple_of(2).min(size);
        let mut parts = vec![0; to * n];
        for (i, all) in parts.chunks_exact_mut(n).enumerate() {
            let (from, own) = self.of(i);
            let first = from.min(size - n);
            all[from - first..][..own.len()].copy_from_slice(own);
            self.from[i] = (first as u32, (i * n) as u32);
        }
        self.from[to].1 = parts.len() as u32;
        self.parts = parts;
        n
    }

    fn of(&self, i: usize) -> (usize, &[u16]) {
        let (from, begin) = self.from[i];
        (from as usize, &self.parts[begin as usize..self.from[i + 1].1 as usize])
    }
}

/// One of the three planes, and how it gets to its size.
struct Plane<'a> {
    px: &'a [u8],
    w: usize,
    /// The columns that are needed.
    span: (usize, usize),
    cols: Mix,
    rows: Mix,
    /// How many parts each column has.
    parts: usize,
    line: Vec<u16>,
}

impl<'a> Plane<'a> {
    /// `x` and `y`: from where to where, in pixels of it.
    fn new(px: &'a [u8], w: usize, x: (f64, f64), y: (f64, f64), to: (usize, usize)) -> Plane<'a> {
        let (mut cols, rows) = (Mix::new(w, x.0, x.1, to.0), Mix::new(px.len() / w, y.0, y.1, to.1));
        let parts = cols.even(w);
        let from = (0..to.0).map(|i| cols.of(i).0).min().unwrap_or(0);
        let end = (0..to.0).map(|i| cols.of(i).0 + cols.of(i).1.len()).max().unwrap_or(0);
        Plane { px, w, span: (from, end), cols, rows, parts, line: vec![0; end - from] }
    }

    fn row(&mut self, y: usize, out: &mut [i16]) {
        let (from, parts) = self.rows.of(y);
        let (a, b) = self.span;
        // Down first: that goes many at once, and leaves less to be done across.
        for (j, &part) in parts.iter().enumerate() {
            let row = &self.px[(from + j) * self.w..][a..b];
            if j == 0 {
                self.line.iter_mut().zip(row).for_each(|(l, &p)| *l = p as u16 * part);
            } else {
                self.line.iter_mut().zip(row).for_each(|(l, &p)| *l += p as u16 * part);
            }
        }
        match self.parts {
            2 => self.across::<2>(out),
            4 => self.across::<4>(out),
            6 => self.across::<6>(out),
            8 => self.across::<8>(out),
            _ => {
                for (i, o) in out.iter_mut().enumerate() {
                    let (from, parts) = self.cols.of(i);
                    *o = sum(&self.line[from - a..][..parts.len()], parts);
                }
            }
        }
    }

    fn across<const N: usize>(&self, out: &mut [i16]) {
        for ((o, &(from, _)), parts) in out.iter_mut().zip(&self.cols.from).zip(self.cols.parts.as_chunks::<N>().0) {
            let px: &[u16; N] = self.line[from as usize - self.span.0..].first_chunk().unwrap();
            *o = sum(px, parts);
        }
    }
}

/// With four more bits than there were.
#[inline(always)]
fn sum(px: &[u16], parts: &[u16]) -> i16 {
    let sum: u32 = px.iter().zip(parts).map(|(&l, &p)| l as u32 * p as u32).sum();
    ((sum + (1 << 11)) >> 12) as i16
}

/// How colours are told from brightness, in parts of 1 << 13.
struct Colors {
    black: i32,
    light: i32,
    red: i32,
    green: (i32, i32),
    blue: i32,
}

impl Colors {
    fn new(l: &Look) -> Colors {
        let (r, b) = match l.matrix {
            1 | 7 => (0.2126, 0.0722),
            4..=6 => (0.299, 0.114),
            9 | 10 => (0.2627, 0.0593),
            // It doesn't say. Large ones are made as television is.
            _ if l.size.0 >= 1280 || l.size.1 > 576 => (0.2126, 0.0722),
            _ => (0.299, 0.114),
        };
        let g = 1.0 - r - b;
        let (light, color) = if l.full { (1.0, 1.0) } else { (255.0 / 219.0, 255.0 / 224.0) };
        let f = |v: f64| (v * 8192.0).round() as i32;
        let (cr, cb) = (2.0 * (1.0 - r) * color, 2.0 * (1.0 - b) * color);
        Colors { black: if l.full { 0 } else { 16 << 4 }, light: f(light), red: f(cr), green: (f(-cb * b / g), f(-cr * r / g)), blue: f(cb) }
    }
}

/// How large it is seen, before it is turned.
pub fn size(l: &Look, aspect: Option<(u32, u32)>) -> (f32, f32) {
    let (w, h) = ((l.size.0 - l.crop[0] - l.crop[1]) as f32, (l.size.1 - l.crop[2] - l.crop[3]) as f32);
    let (a, b) = aspect.unwrap_or(l.aspect);
    let k = a as f32 / b.max(1) as f32;
    // Nobody makes films with pixels longer than this.
    let k = if (0.25..=4.0).contains(&k) { k } else { 1.0 };
    ((w * k).round().max(1.0), h)
}

/// `turn`: how many quarters to the right.
pub fn draw(p: &Pic, l: &Look, aspect: Option<(u32, u32)>, turn: u32, ask: &Ask) -> Picture {
    // As cameras note it for photos.
    let turn = [1, 6, 3, 8][turn as usize & 3];
    let ask = ask.before(turn);
    let (sw, sh) = size(l, aspect);
    let (w, h) = ask.size(sw as usize, sh as usize);
    let [x0, y0, x1, y1] = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]).map(f64::from);
    let (left, top) = (l.crop[0] as f64, l.crop[2] as f64);
    let (long, high) = ((l.size.0 - l.crop[1]) as f64 - left, (l.size.1 - l.crop[3]) as f64 - top);
    let (x, y) = ((left + x0 * long, left + x1 * long), (top + y0 * high, top + y1 * high));
    let mut light = Plane::new(&p.y, l.size.0, x, y, (w, h));
    // Colours belong to the left one of two pixels, and between two rows.
    let (cx, cy) = ((x.0 / 2.0 + 0.25, x.1 / 2.0 + 0.25), (y.0 / 2.0, y.1 / 2.0));
    let mut both = (!l.mono).then(|| p.c.each_ref().map(|c| Plane::new(c, l.size.0 / 2, cx, cy, (w, h))));
    let k = Colors::new(l);
    let mut out = Picture::new(w, h);
    let (mut ly, mut lb, mut lr) = (vec![0i16; w], vec![2048i16; w], vec![2048i16; w]);
    for (j, row) in out.px.chunks_exact_mut(w).enumerate() {
        light.row(j, &mut ly);
        if let Some([b, r]) = &mut both {
            b.row(j, &mut lb);
            r.row(j, &mut lr);
        }
        let n = row.len();
        let (ly, lb, lr) = (&ly[..n], &lb[..n], &lr[..n]);
        for i in 0..n {
            let y = (ly[i] as i32 - k.black) * k.light + (1 << 16);
            let (b, r) = (lb[i] as i32 - 2048, lr[i] as i32 - 2048);
            let q = |v: i32| (v >> 17).clamp(0, 255) as u32;
            row[i] = 0xff00_0000 | q(y + r * k.red) << 16 | q(y + b * k.green.0 + r * k.green.1) << 8 | q(y + b * k.blue);
        }
    }
    picture::turned(out, turn)
}
