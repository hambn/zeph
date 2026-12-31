//! The steps with weights: filters over pictures and products of tables.

use super::mat::{Packed, alone, mul};
use super::net::Spare;
use super::table::Table;

/// Where a filter goes: its size, how far it moves each time, and how far it
/// begins before the picture.
#[derive(Clone, Debug)]
pub struct Way {
    pub size: (usize, usize),
    pub step: (usize, usize),
    /// Above and left, below and right.
    pub before: (usize, usize),
    pub after: (usize, usize),
    /// As many places come out as go in, and what is missing is added after.
    pub same: bool,
}

impl Way {
    /// How far it begins before the picture, and how large the result is.
    pub fn over(&self, h: usize, w: usize) -> ((usize, usize), (usize, usize)) {
        let one = |n: usize, size: usize, step: usize, before: usize, after: usize| {
            if self.same {
                let out = n.div_ceil(step);
                (((out - 1) * step + size).saturating_sub(n) / 2, out)
            } else {
                (before, (n + before + after).checked_sub(size).map_or(0, |n| n / step + 1))
            }
        };
        let (a, b) = (one(h, self.size.0, self.step.0, self.before.0, self.after.0), one(w, self.size.1, self.step.1, self.before.1, self.after.1));
        ((a.0, b.0), (a.1, b.1))
    }
}

#[derive(Clone, Debug)]
pub enum Filter {
    /// Every channel from all of them.
    All(Packed),
    /// Every channel from itself: for each place of the filter, a row.
    Alone(Vec<f32>),
}

/// A filter over a picture.
#[derive(Clone, Debug)]
pub struct Conv {
    pub way: Way,
    pub by: Filter,
    /// What is added to each channel.
    pub more: Vec<f32>,
}

impl Conv {
    /// `w` is (channel out, channel in, row, column).
    pub fn new(way: Way, w: &Table, groups: usize, more: Vec<f32>) -> Result<Conv, String> {
        let [out, inn, kh, kw] = w.dims[..] else { return Err("It has a filter that is not for pictures".into()) };
        let v = w.numbers();
        let at = |o: usize, i: usize, p: usize| v[(o * inn + i) * kh * kw + p];
        let by = if groups == 1 {
            Filter::All(Packed::new(kh * kw * inn, out, |r, o| at(o, r % inn, r / inn)))
        } else if groups == out && inn == 1 {
            Filter::Alone((0..kh * kw * out).map(|i| at(i % out, 0, i / out)).collect())
        } else {
            return Err("It has a filter for groups of channels, which is not known".into());
        };
        Ok(Conv { way, by, more })
    }

    pub fn run(&self, x: &Table, spare: &mut Spare) -> Table {
        let x = &*x.channels_last();
        let (a, n, c, h, w) = (x.numbers(), x.dims[0], x.dims[1], x.dims[2], x.dims[3]);
        let ((top, left), (oh, ow)) = self.way.over(h, w);
        let oc = self.more.len();
        let mut out = spare.empty(n * oh * ow * oc);
        for _ in 0..n * oh * ow {
            out.extend_from_slice(&self.more);
        }
        let (kh, kw) = self.way.size;
        let (sh, sw) = self.way.step;
        for (a, out) in a.chunks_exact((h * w * c).max(1)).zip(out.chunks_exact_mut((oh * ow * oc).max(1))) {
            match &self.by {
                Filter::All(b) if (kh, kw, sh, sw) == (1, 1, 1, 1) && (oh, ow) == (h, w) => {
                    assert_eq!(b.rows, c);
                    mul(a, c, h * w, b, out, oc);
                }
                Filter::All(b) => {
                    assert_eq!(b.rows, c * kh * kw);
                    // What is around each place, in a row of its own.
                    const SOME: usize = 48;
                    let mut around = spare.empty(SOME * b.rows);
                    for (y, out) in out.chunks_exact_mut(ow * oc).enumerate() {
                        for (i, out) in out.chunks_mut(SOME * oc).enumerate() {
                            around.clear();
                            for x in i * SOME..i * SOME + out.len() / oc {
                                for j in 0..kh {
                                    let Some(sy) = (y * sh + j).checked_sub(top).filter(|y| *y < h) else {
                                        around.resize(around.len() + kw * c, 0.0);
                                        continue;
                                    };
                                    let row = &a[sy * w * c..][..w * c];
                                    let from = x * sw;
                                    if from >= left && from - left + kw <= w {
                                        around.extend_from_slice(&row[(from - left) * c..][..kw * c]);
                                        continue;
                                    }
                                    for k in 0..kw {
                                        match (from + k).checked_sub(left).filter(|x| *x < w) {
                                            Some(x) => around.extend_from_slice(&row[x * c..][..c]),
                                            None => around.resize(around.len() + c, 0.0),
                                        }
                                    }
                                }
                            }
                            mul(&around, b.rows, out.len() / oc, b, out, oc);
                        }
                    }
                    spare.back(around);
                }
                Filter::Alone(by) => {
                    assert_eq!(oc, c);
                    let mut taps = Vec::with_capacity(kh * kw);
                    // The places whose surroundings are all in the picture.
                    let first = left.div_ceil(sw).min(ow);
                    let last = (w + left).checked_sub(kw).map_or(0, |n| n / sw + 1).clamp(first, ow);
                    for (y, out) in out.chunks_exact_mut(ow * c).enumerate() {
                        let rows = (0..kh).filter_map(|j| (y * sh + j).checked_sub(top).filter(|y| *y < h).map(|sy| (j, sy)));
                        let mut some = |from: usize, to: usize| {
                            taps.clear();
                            for (j, sy) in rows.clone() {
                                let row = (0..kw).filter_map(|k| (from * sw + k).checked_sub(left).filter(|x| *x < w).map(|x| (sy * w + x, j * kw + k)));
                                taps.extend(row);
                            }
                            alone(a, by, c, &taps, sw, &mut out[from * c..to * c]);
                        };
                        (0..first).chain(last..ow).for_each(|x| some(x, x + 1));
                        if first < last {
                            some(first, last);
                        }
                    }
                }
            }
        }
        picture([n, oc, oh, ow], out)
    }
}

pub fn picture(dims: [usize; 4], v: Vec<f32>) -> Table {
    let mut t = Table::new(&dims, v);
    t.last = true;
    t
}

/// A filter that makes a picture larger: each point gives a small picture.
#[derive(Clone, Debug)]
pub struct Grow {
    pub way: Way,
    by: Packed,
    pub more: Vec<f32>,
}

impl Grow {
    /// `w` is (channel in, channel out, row, column).
    pub fn new(way: Way, w: &Table, more: Vec<f32>) -> Result<Grow, String> {
        let [inn, out, kh, kw] = w.dims[..] else { return Err("It has a filter that is not for pictures".into()) };
        let v = w.numbers();
        let by = Packed::new(inn, kh * kw * out, |i, c| v[(i * out + c % out) * kh * kw + c / out]);
        Ok(Grow { way, by, more })
    }

    pub fn run(&self, x: &Table, spare: &mut Spare) -> Table {
        let x = &*x.channels_last();
        let (a, n, c, h, w) = (x.numbers(), x.dims[0], x.dims[1], x.dims[2], x.dims[3]);
        let ((kh, kw), (sh, sw), oc) = (self.way.size, self.way.step, self.more.len());
        let long = |n: usize, k: usize, s: usize, b: usize, a: usize| ((n - 1) * s + k).saturating_sub(a + b);
        let (oh, ow) = (long(h, kh, sh, self.way.before.0, self.way.after.0), long(w, kw, sw, self.way.before.1, self.way.after.1));
        assert_eq!(self.by.rows, c);
        let mut out = spare.empty(n * oh * ow * oc);
        for _ in 0..n * oh * ow {
            out.extend_from_slice(&self.more);
        }
        let mut row = spare.empty(w * kh * kw * oc);
        for (a, out) in a.chunks_exact(h * w * c).zip(out.chunks_exact_mut((oh * ow * oc).max(1))) {
            for (y, a) in a.chunks_exact(w * c).enumerate() {
                row.clear();
                row.resize(w * kh * kw * oc, 0.0);
                mul(a, c, w, &self.by, &mut row, kh * kw * oc);
                for (x, small) in row.chunks_exact(kh * kw * oc).enumerate() {
                    for (p, v) in small.chunks_exact(oc).enumerate() {
                        let to = ((y * sh + p / kw).checked_sub(self.way.before.0), (x * sw + p % kw).checked_sub(self.way.before.1));
                        if let (Some(ty), Some(tx)) = to
                            && ty < oh
                            && tx < ow
                        {
                            out[(ty * ow + tx) * oc..][..oc].iter_mut().zip(v).for_each(|(o, v)| *o += v);
                        }
                    }
                }
            }
        }
        spare.back(row);
        picture([n, oc, oh, ow], out)
    }
}

/// The product of the last two dimensions with a table that was laid out.
pub fn times(a: &Table, b: &Packed, spare: &mut Spare) -> Table {
    let a = a.plain();
    let mut dims = a.dims.clone();
    let inner = std::mem::replace(dims.last_mut().unwrap(), b.columns);
    assert_eq!(inner, b.rows, "tables that do not fit");
    let mut out = spare.empty(dims.iter().product());
    out.resize(dims.iter().product(), 0.0);
    mul(a.numbers(), inner, a.len() / inner.max(1), b, &mut out, b.columns);
    Table::new(&dims, out)
}

/// The same for two that change, for each of the other dimensions.
pub fn product(a: &Table, b: &Table, spare: &mut Spare) -> Table {
    let (a, b) = (a.plain(), b.plain());
    let ([far @ .., rows, inner], [others @ .., high, columns]) = (&a.dims[..], &b.dims[..]) else { panic!("tables are needed") };
    assert!(inner == high && far == others, "tables that do not fit");
    let mut dims = a.dims.clone();
    *dims.last_mut().unwrap() = *columns;
    let mut out = spare.empty(dims.iter().product());
    out.resize(dims.iter().product(), 0.0);
    for i in 0..far.iter().product() {
        let b = &b.numbers()[i * inner * columns..][..inner * columns];
        let b = Packed::new(*inner, *columns, |r, c| b[r * columns + c]);
        mul(&a.numbers()[i * rows * inner..], *inner, *rows, &b, &mut out[i * rows * columns..], *columns);
    }
    Table::new(&dims, out)
}

impl Conv {
    /// Make each channel that comes out stronger or weaker.
    pub fn scale(&mut self, times: &[f32]) {
        match &mut self.by {
            Filter::All(b) => b.scale(times),
            Filter::Alone(b) => b.chunks_exact_mut(times.len()).for_each(|r| r.iter_mut().zip(times).for_each(|(v, t)| *v *= t)),
        }
    }
}
