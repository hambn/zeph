//! Changing the size of a picture while it comes, row by row, so that a large
//! one is never there as a whole.

use crate::picture::{MAX_PIXELS, MOST_PIXELS, Picture};

/// How a picture is wanted.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// No larger than this.
    pub w: usize,
    pub h: usize,
    /// Only this part of it, from where to where in both ways, each from 0 to
    /// 1. That fills the size.
    pub part: Option<[f32; 4]>,
}

impl Ask {
    pub const ALL: Ask = Ask { w: usize::MAX, h: usize::MAX, part: None };

    pub fn fit(w: usize, h: usize) -> Ask {
        Ask { w, h, part: None }
    }

    /// Whether a picture of this size can be made of one that is `w` by `h`.
    pub fn sane(&self, w: usize, h: usize) -> bool {
        if w == 0 || h == 0 || w.checked_mul(h).is_none_or(|n| n > MAX_PIXELS) {
            return false;
        }
        let (ow, oh) = self.size(w, h);
        ow * oh <= MOST_PIXELS
    }

    /// How large a picture is made of one that is `w` by `h`.
    pub fn size(&self, w: usize, h: usize) -> (usize, usize) {
        if self.part.is_some() {
            return (self.w.max(1), self.h.max(1));
        }
        if w <= self.w && h <= self.h {
            return (w, h);
        }
        let k = (self.w as f32 / w as f32).min(self.h as f32 / h as f32);
        (((w as f32 * k).round() as usize).max(1), ((h as f32 * k).round() as usize).max(1))
    }

    /// The first and the last, and one more, column and row that are needed of
    /// a picture that is `w` by `h`.
    pub fn reach(&self, w: usize, h: usize) -> (usize, usize, usize, usize) {
        let Some(p) = self.part else { return (0, w, 0, h) };
        let one = |a: f32, b: f32, n: usize, to: usize| {
            let over = ((b - a) * n as f32 / to as f32).max(1.0) + 1.0;
            (((a * n as f32 - over).floor().max(0.0) as usize).min(n - 1), ((b * n as f32 + over).ceil().max(1.0) as usize).min(n))
        };
        let ((x0, x1), (y0, y1)) = (one(p[0], p[2], w, self.w), one(p[1], p[3], h, self.h));
        (x0, x1.max(x0 + 1), y0, y1.max(y0 + 1))
    }

    /// The same for a picture that is to be turned afterwards.
    pub fn before(&self, turn: u32) -> Ask {
        let mut a = *self;
        if turn >= 5 {
            (a.w, a.h) = (a.h, a.w);
        }
        a.part = self.part.map(|[x0, y0, x1, y1]| match turn {
            2 => [1.0 - x1, y0, 1.0 - x0, y1],
            3 => [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0],
            4 => [x0, 1.0 - y1, x1, 1.0 - y0],
            5 => [y0, x0, y1, x1],
            6 => [y0, 1.0 - x1, y1, 1.0 - x0],
            7 => [1.0 - y1, 1.0 - x1, 1.0 - y0, 1.0 - x0],
            8 => [1.0 - y1, x0, 1.0 - y0, x1],
            _ => [x0, y0, x1, y1],
        });
        a
    }
}

/// For every pixel in one direction: the first one it is made of, and how much
/// of it and of those after it.
struct Mix {
    from: Vec<u32>,
    begin: Vec<u32>,
    all: Vec<f32>,
}

impl Mix {
    fn new(size: usize, a: f32, b: f32, to: usize) -> Mix {
        let ratio = (b - a) as f64 * size as f64 / to as f64;
        let reach = ratio.max(1.0);
        let mut m = Mix { from: Vec::with_capacity(to), begin: Vec::with_capacity(to + 1), all: Vec::new() };
        for i in 0..to {
            let c = a as f64 * size as f64 + (i as f64 + 0.5) * ratio;
            let lo = ((c - reach).floor().max(0.0) as usize).min(size - 1);
            let hi = ((c + reach).ceil().max(0.0) as usize).clamp(lo + 1, size);
            let start = m.all.len();
            m.all.extend((lo..hi).map(|j| (1.0 - ((j as f64 + 0.5 - c) / reach).abs()).max(0.0) as f32));
            let sum: f32 = m.all[start..].iter().sum();
            if sum > 0.0 {
                m.all[start..].iter_mut().for_each(|w| *w /= sum);
            } else {
                m.all[start] = 1.0;
            }
            m.from.push(lo as u32);
            m.begin.push(start as u32);
        }
        m.begin.push(m.all.len() as u32);
        m
    }

    fn of(&self, i: usize) -> (usize, &[f32]) {
        (self.from[i] as usize, &self.all[self.begin[i] as usize..self.begin[i + 1] as usize])
    }
}

/// Takes the rows of a picture in their order, and makes one of the size that
/// is wanted.
pub struct Shrink {
    out: Picture,
    /// Nothing to change.
    same: bool,
    cols: Mix,
    rows: Mix,
    /// The row that is made next, and what is there already of it and of those
    /// after it.
    next: usize,
    open: std::collections::VecDeque<Vec<[f32; 4]>>,
    spare: Vec<Vec<[f32; 4]>>,
    line: Vec<[f32; 4]>,
}

impl Shrink {
    pub fn new(w: usize, h: usize, ask: &Ask) -> Shrink {
        let (ow, oh) = ask.size(w, h);
        let same = ask.part.is_none() && (ow, oh) == (w, h);
        let p = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let mix = |n: usize, a: f32, b: f32, to: usize| if same { Mix::new(1, 0.0, 1.0, 0) } else { Mix::new(n, a, b, to) };
        Shrink {
            out: Picture::new(ow, oh),
            same,
            cols: mix(w, p[0], p[2], ow),
            rows: mix(h, p[1], p[3], oh),
            next: 0,
            open: Default::default(),
            spare: Vec::new(),
            line: Vec::new(),
        }
    }

    /// Whether nothing more is needed.
    pub fn done(&self) -> bool {
        self.next >= self.out.h
    }

    /// Row `j`. Those that no pixel is made of may be left out.
    pub fn row(&mut self, j: usize, px: &[u32]) {
        let w = self.out.w;
        if self.done() {
            return;
        }
        if self.same {
            self.out.px[j * w..(j + 1) * w].copy_from_slice(px);
            self.next = j + 1;
            return;
        }
        let split = |p: u32| [(p & 255) as f32, (p >> 8 & 255) as f32, (p >> 16 & 255) as f32, (p >> 24) as f32];
        let mut made = false;
        let mut y = self.next;
        while y < self.out.h {
            let (from, ws) = self.rows.of(y);
            if from > j {
                break;
            }
            if let Some(k) = ws.get(j - from) {
                if !made {
                    made = true;
                    self.line.clear();
                    for x in 0..w {
                        let (lo, ws) = self.cols.of(x);
                        let mut a = [0f32; 4];
                        for (p, w) in px[lo..lo + ws.len()].iter().zip(ws) {
                            let p = split(*p);
                            for i in 0..4 {
                                a[i] += p[i] * w;
                            }
                        }
                        self.line.push(a);
                    }
                }
                while self.open.len() <= y - self.next {
                    let mut v = self.spare.pop().unwrap_or_default();
                    v.clear();
                    v.resize(w, [0.0; 4]);
                    self.open.push_back(v);
                }
                for (o, l) in self.open[y - self.next].iter_mut().zip(&self.line) {
                    for i in 0..4 {
                        o[i] += l[i] * k;
                    }
                }
            }
            y += 1;
        }
        while !self.done() {
            let (from, ws) = self.rows.of(self.next);
            if from + ws.len() > j + 1 {
                break;
            }
            self.put();
        }
    }

    fn put(&mut self) {
        let w = self.out.w;
        if let Some(line) = self.open.pop_front() {
            let q = |v: f32| (v + 0.5) as u32;
            for (o, a) in self.out.px[self.next * w..].iter_mut().zip(&line) {
                *o = q(a[3]) << 24 | q(a[2]) << 16 | q(a[1]) << 8 | q(a[0]);
            }
            self.spare.push(line);
        }
        self.next += 1;
    }

    /// The picture, as far as rows came.
    pub fn finish(mut self) -> Picture {
        while !self.same && !self.open.is_empty() && !self.done() {
            self.put();
        }
        self.out
    }
}
