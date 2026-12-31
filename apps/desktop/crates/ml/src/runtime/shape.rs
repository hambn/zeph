//! The steps that only move numbers, or take the middle or most of some.

use super::every::{Two, both, into};
use super::net::Spare;
use super::ops::{Way, picture};
use super::table::{Data, Table, every};
use std::sync::Arc;

/// Which one a negative number means, counted from the end.
pub fn axis(a: i64, rank: usize) -> usize {
    if a < 0 { (a + rank as i64) as usize } else { a as usize }
}

/// What two dimensions become when one of them may be repeated.
fn wider(a: &[usize], b: &[usize]) -> Vec<usize> {
    let n = a.len().max(b.len());
    let at = |v: &[usize], i: usize| (i + v.len()).checked_sub(n).map_or(1, |i| v[i]);
    (0..n)
        .map(|i| match (at(a, i), at(b, i)) {
            (1, y) => y,
            (x, y) => {
                assert!(x == y || y == 1, "tables that do not fit");
                x
            }
        })
        .collect()
}

/// `a` with `b`, number by number.
pub fn two(kind: Two, a: Arc<Table>, b: Arc<Table>, spare: &mut Spare) -> Table {
    if let (Data::I(x), Data::I(y)) = (&a.data, &b.data) {
        let dims = wider(&a.dims, &b.dims);
        let n = dims.iter().product::<usize>();
        assert!([x.len(), y.len()].iter().all(|l| *l == n || *l == 1));
        let v = (0..n).map(|i| kind.of(x[i % x.len()] as f32, y[i % y.len()] as f32) as i64).collect();
        return Table::whole(&dims, v);
    }
    let dims = wider(&a.dims, &b.dims);
    let last = dims.len() == 4 && (a.last || b.last);
    let order: Vec<usize> = if last { vec![0, 2, 3, 1] } else { (0..dims.len()).collect() };
    // How far apart the numbers are in each, or 0 where one is repeated.
    let steps = |t: &Table| {
        let (s, off) = (t.steps(), dims.len() - t.dims.len());
        order.iter().map(|d| d.checked_sub(off).filter(|d| t.dims[*d] > 1).map_or(0, |d| s[d])).collect::<Vec<_>>()
    };
    let (sa, sb) = (steps(&a), steps(&b));
    let sizes: Vec<usize> = order.iter().map(|d| dims[*d]).collect();
    // Near dimensions that go on without a gap in both are one.
    let (mut near, mut from) = (1, order.len());
    let (mut goes_a, mut goes_b) = (false, false);
    while let Some(d) = from.checked_sub(1) {
        if sizes[d] == 1 {
            from = d;
            continue;
        }
        let (ga, gb) = (sa[d] == near, sb[d] == near);
        let fits = |goes: bool, step: usize| if goes { step == near } else { step == 0 };
        if near == 1 && (ga || sa[d] == 0) && (gb || sb[d] == 0) {
            (goes_a, goes_b) = (ga, gb);
        } else if near == 1 || !fits(goes_a, sa[d]) || !fits(goes_b, sb[d]) {
            break;
        }
        near *= sizes[d];
        from = d;
    }
    let n = sizes.iter().product::<usize>();
    let whole = |t: &Table, s: &[usize]| t.dims == dims && (t.last == last) && s.iter().zip(&sizes).all(|(s, n)| *s > 0 || *n == 1);
    let far: Vec<(usize, [usize; 2])> = (0..from).map(|d| (sizes[d], [sa[d], sb[d]])).collect();
    // Into one of them, if nobody needs it any more.
    for turned in [false, true] {
        let (t, s) = if turned { (&b, &sb) } else { (&a, &sa) };
        if !whole(t, s) || Arc::strong_count(t) != 1 {
            continue;
        }
        let (mut t, other, goes) = if turned { (b, a, goes_a) } else { (a, b, goes_b) };
        let t = Arc::get_mut(&mut t).map(|t| std::mem::replace(t, Table::new(&[0], Vec::new()))).unwrap();
        let mut t = t;
        let v = t.numbers_mut();
        let o = other.numbers();
        let mut at = 0;
        every(&far, &mut |p| {
            into(kind, &mut v[at..at + near], (&o[p[usize::from(!turned)]..][..if goes { near } else { 1 }], goes), turned);
            at += near;
        });
        if let Some(o) = Arc::into_inner(other) {
            spare.keep(o);
        }
        return t;
    }
    let mut out = spare.empty(n);
    out.resize(n, 0.0);
    let (x, y) = (a.numbers(), b.numbers());
    let mut at = 0;
    every(&far, &mut |[p, q]| {
        both(kind, &mut out[at..at + near], (&x[p..][..if goes_a { near } else { 1 }], goes_a), (&y[q..][..if goes_b { near } else { 1 }], goes_b));
        at += near;
    });
    let mut t = Table::new(&dims, out);
    t.last = last;
    t
}

/// The middle over these dimensions, which stay as one.
pub fn mean(t: &Table, axes: &[i64], keep: bool) -> Table {
    let rank = t.dims.len();
    let axes: Vec<usize> = axes.iter().map(|a| axis(*a, rank)).collect();
    let dims: Vec<usize> = (0..rank).map(|d| if axes.contains(&d) { 1 } else { t.dims[d] }).collect();
    let (steps, order) = (t.steps(), t.order());
    let mut to = vec![0; rank];
    let mut n = 1;
    for d in (0..rank).rev() {
        if !axes.contains(&d) {
            to[d] = n;
        }
        n *= dims[d];
    }
    let mut out = vec![0f32; n];
    let v = t.numbers();
    let (near, far) = order.split_last().unwrap();
    let (count, step, side) = (t.dims[*near], steps[*near], to[*near]);
    every(&far.iter().map(|d| (t.dims[*d], [steps[*d], to[*d]])).collect::<Vec<_>>(), &mut |[p, q]| {
        let row = &v[p..][..(count - 1) * step + 1];
        if side == 0 {
            out[q] += row.iter().sum::<f32>();
        } else {
            out[q..].iter_mut().step_by(side).zip(row).for_each(|(o, v)| *o += v);
        }
    });
    let k = 1.0 / axes.iter().map(|d| t.dims[*d]).product::<usize>().max(1) as f32;
    out.iter_mut().for_each(|v| *v *= k);
    let dims: Vec<usize> = if keep { dims } else { (0..rank).filter(|d| !axes.contains(d)).map(|d| t.dims[d]).collect() };
    Table::new(&dims, out)
}

/// The most, or the middle, of what a window over the picture shows.
pub fn pool(x: &Table, way: &Way, most: bool, spare: &mut Spare) -> Table {
    let x = &*x.channels_last();
    let (a, n, c, h, w) = (x.numbers(), x.dims[0], x.dims[1], x.dims[2], x.dims[3]);
    let ((top, left), (oh, ow)) = way.over(h, w);
    let mut out = spare.empty(n * oh * ow * c);
    for a in a.chunks_exact(h * w * c) {
        for (y, x) in (0..oh).flat_map(|y| (0..ow).map(move |x| (y, x))) {
            let at = out.len();
            out.resize(at + c, if most { f32::MIN } else { 0.0 });
            let mut seen = 0;
            for (j, i) in (0..way.size.0).flat_map(|j| (0..way.size.1).map(move |i| (j, i))) {
                let (Some(sy), Some(sx)) = ((y * way.step.0 + j).checked_sub(top), (x * way.step.1 + i).checked_sub(left)) else { continue };
                if sy < h && sx < w {
                    seen += 1;
                    let v = &a[(sy * w + sx) * c..][..c];
                    if most {
                        out[at..].iter_mut().zip(v).for_each(|(o, v)| *o = o.max(*v));
                    } else {
                        out[at..].iter_mut().zip(v).for_each(|(o, v)| *o += v);
                    }
                }
            }
            if !most {
                out[at..].iter_mut().for_each(|v| *v /= seen.max(1) as f32);
            }
        }
    }
    picture([n, c, oh, ow], out)
}

/// Larger by repeating each point.
pub fn larger(x: &Table, oh: usize, ow: usize, spare: &mut Spare) -> Table {
    let x = &*x.channels_last();
    let (a, n, c, h, w) = (x.numbers(), x.dims[0], x.dims[1], x.dims[2], x.dims[3]);
    let mut out = spare.empty(n * oh * ow * c);
    for a in a.chunks_exact(h * w * c) {
        for y in 0..oh {
            let row = &a[y * h / oh * w * c..][..w * c];
            (0..ow).for_each(|x| out.extend_from_slice(&row[x * w / ow * c..][..c]));
        }
    }
    picture([n, c, oh, ow], out)
}

/// One after the other along a dimension.
pub fn join(all: &[Arc<Table>], along: i64, spare: &mut Spare) -> Table {
    let d = axis(along, all[0].dims.len());
    let mut dims = all[0].dims.clone();
    dims[d] = all.iter().map(|t| t.dims[d]).sum();
    if all.iter().any(|t| matches!(t.data, Data::I(_))) {
        assert_eq!(dims.len(), 1);
        return Table::whole(&dims, all.iter().flat_map(|t| t.wholes().to_vec()).collect());
    }
    let last = all.iter().any(|t| t.last);
    let all: Vec<_> = all.iter().map(|t| if last { t.channels_last() } else { t.plain() }).collect();
    // How many numbers of each stay together, and how often.
    let order = all[0].order();
    let at = order.iter().position(|o| *o == d).unwrap();
    let often: usize = order[..at].iter().map(|o| dims[*o]).product();
    let mut out = spare.empty(dims.iter().product());
    for i in 0..often {
        for t in &all {
            let n = t.len() / often.max(1);
            out.extend_from_slice(&t.numbers()[i * n..][..n]);
        }
    }
    let mut t = Table::new(&dims, out);
    t.last = last;
    t
}

/// With its dimensions in another order.
pub fn turned(t: &Table, order: &[i64]) -> Table {
    let order: Vec<usize> = order.iter().map(|d| *d as usize).collect();
    let dims: Vec<usize> = order.iter().map(|d| t.dims[*d]).collect();
    Table::new(&dims, t.arranged(&order))
}

/// The dimensions asked for: 0 is as before, and -1 whatever is left.
pub fn reshape(t: &Table, to: &[i64]) -> Vec<usize> {
    let mut dims: Vec<usize> = to.iter().enumerate().map(|(i, d)| if *d == 0 { t.dims[i] } else { (*d).max(1) as usize }).collect();
    if let Some(i) = to.iter().position(|d| *d == -1) {
        dims[i] = t.len() / dims.iter().product::<usize>().max(1);
    }
    dims
}

/// Without those dimensions, which are one, or with new ones.
pub fn squeezed(dims: &[usize], axes: &[i64], more: bool) -> Vec<usize> {
    if more {
        let rank = dims.len() + axes.len();
        let axes: Vec<usize> = axes.iter().map(|a| axis(*a, rank)).collect();
        let mut d = dims.iter();
        (0..rank).map(|i| if axes.contains(&i) { 1 } else { *d.next().unwrap() }).collect()
    } else {
        let axes: Vec<usize> = axes.iter().map(|a| axis(*a, dims.len())).collect();
        dims.iter().enumerate().filter(|(i, d)| **d != 1 || !(axes.is_empty() || axes.contains(i))).map(|(_, d)| *d).collect()
    }
}

/// From, to and along which dimensions; only whole steps forward.
pub fn part(t: &Table, from: &[i64], to: &[i64], axes: &[i64]) -> Table {
    let mut range: Vec<(usize, usize)> = t.dims.iter().map(|d| (0, *d)).collect();
    for (i, (f, e)) in from.iter().zip(to).enumerate() {
        let d = axes.get(i).map_or(i, |a| axis(*a, t.dims.len()));
        let n = t.dims[d] as i64;
        let at = |v: i64| (if v < 0 { v + n } else { v }).clamp(0, n) as usize;
        range[d] = (at(*f), at(*e).max(at(*f)));
    }
    let dims: Vec<usize> = range.iter().map(|r| r.1 - r.0).collect();
    let t = t.plain();
    let steps = t.steps();
    let first: usize = range.iter().zip(&steps).map(|(r, s)| r.0 * s).sum();
    let places: Vec<(usize, [usize; 1])> = dims.iter().zip(&steps).map(|(d, s)| (*d, [*s])).collect();
    match &t.data {
        Data::I(v) => {
            let mut out = Vec::new();
            every(&places, &mut |[p]| out.push(v[first + p]));
            Table::whole(&dims, out)
        }
        Data::F(v) => {
            let mut out = Vec::new();
            every(&places, &mut |[p]| out.push(v[first + p]));
            Table::new(&dims, out)
        }
    }
}
