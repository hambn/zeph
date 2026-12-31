//! Foretelling pixels from those around them in the same picture.

/// What is known around a block.
#[derive(Clone, Copy)]
pub struct Near {
    pub left: bool,
    pub top: bool,
    pub corner: bool,
    /// Above and to the right.
    pub right: bool,
}

/// From the lowest pixel at the left, up to the corner at `N`, and on to the last above at the right, which is there twice.
type Edge = [i32; 26];

fn edge<const N: usize>(px: &[u8], stride: usize, at: usize, near: Near) -> Edge {
    let mut e = [128; 26];
    if near.left {
        for i in 0..N {
            e[N - 1 - i] = px[at + i * stride - 1] as i32;
        }
    }
    if near.corner {
        e[N] = px[at - stride - 1] as i32;
    }
    if near.top {
        let n = if near.right { N * 2 } else { N };
        for (e, &p) in e[N + 1..].iter_mut().zip(&px[at - stride..at - stride + n]) {
            *e = p as i32;
        }
        let last = e[N + n];
        e[N + n + 1..=3 * N + 1].fill(last);
    }
    e
}

/// Blocks of 8 are foretold from edges made softer.
fn soften(e: &Edge, near: Near) -> Edge {
    const N: usize = 8;
    let mut o = *e;
    if near.left {
        o[0] = (e[1] + 3 * e[0] + 2) >> 2;
        for k in 1..N {
            o[k] = (e[k - 1] + 2 * e[k] + e[k + 1] + 2) >> 2;
        }
        if !near.corner {
            o[N - 1] = (3 * e[N - 1] + e[N - 2] + 2) >> 2;
        }
    }
    if near.corner {
        let (l, t) = (if near.left { e[N - 1] } else { e[N] }, if near.top { e[N + 1] } else { e[N] });
        o[N] = (l + 2 * e[N] + t + 2) >> 2;
    }
    if near.top {
        for k in N + 1..=3 * N {
            o[k] = (e[k - 1] + 2 * e[k] + e[k + 1] + 2) >> 2;
        }
        if !near.corner {
            o[N + 1] = (3 * e[N + 1] + e[N + 2] + 2) >> 2;
        }
        o[3 * N + 1] = o[3 * N];
    }
    o
}

/// Nothing when the pixels it needs are not known.
pub fn small<const N: usize>(px: &mut [u8], stride: usize, at: usize, mode: u8, near: Near) -> Option<()> {
    let ok = match mode {
        0 | 3 | 7 => near.top,
        1 | 8 => near.left,
        2 => true,
        4..=6 => near.top && near.left && near.corner,
        _ => false,
    };
    if !ok {
        return None;
    }
    let mut e = edge::<N>(px, stride, at, near);
    if N == 8 {
        e = soften(&e, near);
    }
    let two = |k: usize| (e[k] + e[k + 1] + 1) >> 1;
    let three = |k: usize| (e[k - 1] + 2 * e[k] + e[k + 1] + 2) >> 2;
    let left = |j: usize| e[N - 1 - j.min(N - 1)];
    let mut put = |f: &dyn Fn(usize, usize) -> i32| {
        for (y, row) in px[at..].chunks_mut(stride).take(N).enumerate() {
            for (x, p) in row[..N].iter_mut().enumerate() {
                *p = f(x, y) as u8;
            }
        }
    };
    match mode {
        0 => put(&|x, _| e[N + 1 + x]),
        1 => put(&|_, y| e[N - 1 - y]),
        2 => {
            let sum = |r: std::ops::Range<usize>| e[r].iter().sum::<i32>();
            let n = N as i32;
            let v = match (near.left, near.top) {
                (true, true) => (sum(0..N) + sum(N + 1..2 * N + 1) + n) / (2 * n),
                (true, false) => (sum(0..N) + n / 2) / n,
                (false, true) => (sum(N + 1..2 * N + 1) + n / 2) / n,
                _ => 128,
            };
            put(&|_, _| v)
        }
        3 => put(&|x, y| three(N + 2 + x + y)),
        4 => put(&|x, y| three(N + x - y)),
        5 => put(&|x, y| match 2 * x as i32 - y as i32 {
            z if z >= 0 && z & 1 == 0 => two(N + x - (y >> 1)),
            z if z >= -1 => three(N + x - (y >> 1)),
            _ => three(N + 1 + 2 * x - y),
        }),
        6 => put(&|x, y| match 2 * y as i32 - x as i32 {
            z if z >= 0 && z & 1 == 0 => two(N - 1 + (x >> 1) - y),
            z if z >= -1 => three(N + (x >> 1) - y),
            _ => three(N - 1 + x - 2 * y),
        }),
        7 => put(&|x, y| if y & 1 == 0 { two(N + 1 + x + (y >> 1)) } else { three(N + 2 + x + (y >> 1)) }),
        _ => put(&|x, y| {
            let j = y + (x >> 1);
            if x & 1 == 0 { (left(j) + left(j + 1) + 1) >> 1 } else { (left(j) + 2 * left(j + 1) + left(j + 2) + 2) >> 2 }
        }),
    }
    Some(())
}

/// A slope over the whole block.
fn slope<const N: usize>(px: &mut [u8], stride: usize, at: usize) {
    let up = |x: usize| px[at - stride + x - 1] as i32;
    let left = |y: usize| px[at + y * stride - stride - 1] as i32;
    let half = N / 2;
    let (mut h, mut v) = (0, 0);
    for i in 1..=half {
        h += i as i32 * (up(half + i) - up(half - i));
        v += i as i32 * (left(half + i) - left(half - i));
    }
    let by = |s: i32| if N == 16 { (5 * s + 32) >> 6 } else { (34 * s + 32) >> 6 };
    let (b, c) = (by(h), by(v));
    let a = 16 * (up(N) + left(N)) + 16 - (half as i32 - 1) * (b + c);
    for (y, row) in px[at..].chunks_mut(stride).take(N).enumerate() {
        let from = a + c * y as i32;
        for (x, p) in row[..N].iter_mut().enumerate() {
            *p = ((from + b * x as i32) >> 5).clamp(0, 255) as u8;
        }
    }
}

fn down<const N: usize>(px: &mut [u8], stride: usize, at: usize) {
    let mut top = [0; 16];
    top[..N].copy_from_slice(&px[at - stride..at - stride + N]);
    for row in px[at..].chunks_mut(stride).take(N) {
        row[..N].copy_from_slice(&top[..N]);
    }
}

fn across<const N: usize>(px: &mut [u8], stride: usize, at: usize) {
    for y in 0..N {
        let v = px[at + y * stride - 1];
        px[at + y * stride..][..N].fill(v);
    }
}

fn fill(px: &mut [u8], stride: usize, at: usize, n: usize, v: u32) {
    for row in px[at..].chunks_mut(stride).take(n) {
        row[..n].fill(v as u8);
    }
}

fn above(px: &[u8], stride: usize, at: usize, n: usize) -> u32 {
    px[at - stride..at - stride + n].iter().map(|&p| p as u32).sum()
}

fn beside(px: &[u8], stride: usize, at: usize, n: usize) -> u32 {
    (0..n).map(|y| px[at + y * stride - 1] as u32).sum()
}

/// A whole block of 16.
pub fn large(px: &mut [u8], stride: usize, at: usize, mode: u8, near: Near) -> Option<()> {
    match mode {
        0 if near.top => down::<16>(px, stride, at),
        1 if near.left => across::<16>(px, stride, at),
        2 => {
            let v = match (near.left, near.top) {
                (true, true) => (above(px, stride, at, 16) + beside(px, stride, at, 16) + 16) >> 5,
                (true, false) => (beside(px, stride, at, 16) + 8) >> 4,
                (false, true) => (above(px, stride, at, 16) + 8) >> 4,
                _ => 128,
            };
            fill(px, stride, at, 16, v);
        }
        3 if near.top && near.left && near.corner => slope::<16>(px, stride, at),
        _ => return None,
    }
    Some(())
}

/// The 8 x 8 pixels of a colour.
pub fn color(px: &mut [u8], stride: usize, at: usize, mode: u8, near: Near) -> Option<()> {
    match mode {
        0 => {
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                // From the block's own edges, though they are those of all four.
                let top = near.top.then(|| above(px, stride, at + x * 4, 4));
                let left = near.left.then(|| beside(px, stride, at + y * 4 * stride, 4));
                let v = match (left, top) {
                    (Some(l), Some(t)) if x == y => (l + t + 4) >> 3,
                    (Some(l), Some(t)) => ((if x == 1 { t } else { l }) + 2) >> 2,
                    (Some(v), None) | (None, Some(v)) => (v + 2) >> 2,
                    _ => 128,
                };
                fill(px, stride, at + x * 4 + y * 4 * stride, 4, v);
            }
        }
        1 if near.left => across::<8>(px, stride, at),
        2 if near.top => down::<8>(px, stride, at),
        3 if near.top && near.left && near.corner => slope::<8>(px, stride, at),
        _ => return None,
    }
    Some(())
}
