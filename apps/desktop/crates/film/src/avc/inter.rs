//! Foretelling pixels from other pictures, moved by quarters of a pixel.

use super::pic::Pic;

/// Where the pixels made last are, for all three planes.
pub struct Made {
    pub y: [u8; 256],
    pub c: [[u8; 64]; 2],
}

impl Made {
    pub const NEW: Made = Made { y: [0; 256], c: [[0; 64]; 2] };
}

/// As wide as a block with the pixels around it that are asked for.
const ROOM: usize = 24;

/// A piece of a plane. Outside, the pixels at the edge go on.
#[inline]
fn piece<'a>(px: &'a [u8], pw: usize, ph: usize, (x, y): (i32, i32), (w, h): (usize, usize), room: &'a mut [u8; ROOM * ROOM]) -> (&'a [u8], usize) {
    if x >= 0 && y >= 0 && x as usize + w <= pw && y as usize + h <= ph {
        return (&px[y as usize * pw + x as usize..], pw);
    }
    for (j, out) in room.chunks_exact_mut(ROOM).take(h).enumerate() {
        let row = &px[(y + j as i32).clamp(0, ph as i32 - 1) as usize * pw..][..pw];
        for (i, o) in out[..w].iter_mut().enumerate() {
            *o = row[(x + i as i32).clamp(0, pw as i32 - 1) as usize];
        }
    }
    (room, ROOM)
}

#[inline(always)]
fn six(a: i16, b: i16, c: i16, d: i16, e: i16, f: i16) -> i16 {
    a + f - 5 * (b + e) + 20 * (c + d)
}

#[inline(always)]
fn clip(v: i16) -> u8 {
    v.clamp(0, 255) as u8
}

type Block = [[u8; 16]; 16];

/// `s` begins two pixels to the left of and above the block, and has five more than it both ways.
#[inline]
fn whole<const W: usize>(s: &[u8], stride: usize, h: usize, (dx, dy): (usize, usize), o: &mut Block) {
    for (o, r) in o[..h].iter_mut().zip(s[(2 + dy) * stride + 2 + dx..].chunks(stride)) {
        o[..W].copy_from_slice(&r[..W]);
    }
}

#[inline]
fn across<const W: usize>(s: &[u8], stride: usize, h: usize, dy: usize, o: &mut Block) {
    for (o, r) in o[..h].iter_mut().zip(s[(2 + dy) * stride..].chunks(stride)) {
        let r = &r[..W + 5];
        let o: &mut [u8; W] = (&mut o[..W]).try_into().unwrap();
        for x in 0..W {
            let p = |k: usize| r[x + k] as i16;
            o[x] = clip((six(p(0), p(1), p(2), p(3), p(4), p(5)) + 16) >> 5);
        }
    }
}

#[inline]
fn down<const W: usize>(s: &[u8], stride: usize, h: usize, dx: usize, o: &mut Block) {
    for (y, o) in o[..h].iter_mut().enumerate() {
        let r: [&[u8; W]; 6] = std::array::from_fn(|k| s[(y + k) * stride + 2 + dx..][..W].try_into().unwrap());
        for x in 0..W {
            let p = |k: usize| r[k][x] as i16;
            o[x] = clip((six(p(0), p(1), p(2), p(3), p(4), p(5)) + 16) >> 5);
        }
    }
}

/// In the middle of four pixels.
#[inline]
fn middle<const W: usize>(s: &[u8], stride: usize, h: usize, o: &mut Block) {
    let mut t = [[0i16; 16]; 21];
    for (t, r) in t[..h + 5].iter_mut().zip(s.chunks(stride)) {
        let r = &r[..W + 5];
        for x in 0..W {
            let p = |k: usize| r[x + k] as i16;
            t[x] = six(p(0), p(1), p(2), p(3), p(4), p(5));
        }
    }
    for (y, o) in o[..h].iter_mut().enumerate() {
        let r: &[[i16; 16]; 6] = t[y..y + 6].try_into().unwrap();
        for x in 0..W {
            let p = |k: usize| r[k][x] as i32;
            o[x] = ((p(0) + p(5) - 5 * (p(1) + p(4)) + 20 * (p(2) + p(3)) + 512) >> 10).clamp(0, 255) as u8;
        }
    }
}

fn luma<const W: usize>(s: &[u8], stride: usize, h: usize, fx: usize, fy: usize, o: &mut Block) {
    let mut other = [[0; 16]; 16];
    let t = &mut other;
    match (fx, fy) {
        (0, 0) => return whole::<W>(s, stride, h, (0, 0), o),
        (2, 0) => return across::<W>(s, stride, h, 0, o),
        (0, 2) => return down::<W>(s, stride, h, 0, o),
        (2, 2) => return middle::<W>(s, stride, h, o),
        (_, 0) => {
            across::<W>(s, stride, h, 0, o);
            whole::<W>(s, stride, h, (fx / 2, 0), t);
        }
        (0, _) => {
            down::<W>(s, stride, h, 0, o);
            whole::<W>(s, stride, h, (0, fy / 2), t);
        }
        (2, _) => {
            middle::<W>(s, stride, h, o);
            across::<W>(s, stride, h, fy / 2, t);
        }
        (_, 2) => {
            middle::<W>(s, stride, h, o);
            down::<W>(s, stride, h, fx / 2, t);
        }
        _ => {
            across::<W>(s, stride, h, fy / 2, o);
            down::<W>(s, stride, h, fx / 2, t);
        }
    }
    for (o, t) in o[..h].iter_mut().zip(t) {
        for x in 0..W {
            o[x] = ((o[x] as u16 + t[x] as u16 + 1) >> 1) as u8;
        }
    }
}

#[inline]
fn color<const W: usize>(s: &[u8], stride: usize, h: usize, fx: u16, fy: u16, o: &mut [[u8; 8]]) {
    let (a, b, c, d) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy);
    for (y, o) in o[..h].iter_mut().enumerate() {
        let (r, n) = (&s[y * stride..][..W + 1], &s[(y + 1) * stride..][..W + 1]);
        for x in 0..W {
            o[x] = ((a * r[x] as u16 + b * r[x + 1] as u16 + c * n[x] as u16 + d * n[x + 1] as u16 + 32) >> 6) as u8;
        }
    }
}

/// Takes a block of `w` x `h` at `x`, `y` out of `r`, moved by `mv`.
pub fn take(r: &Pic, (x, y): (usize, usize), (w, h): (usize, usize), mv: [i16; 2], mono: bool, out: &mut Made) {
    let mut room = [0; ROOM * ROOM];
    let (pw, ph) = (r.w * 16, r.h * 16);
    let (qx, qy) = (x as i32 * 4 + mv[0] as i32, y as i32 * 4 + mv[1] as i32);
    let (s, stride) = piece(&r.y, pw, ph, ((qx >> 2) - 2, (qy >> 2) - 2), (w + 5, h + 5), &mut room);
    let o: &mut Block = out.y.as_chunks_mut::<16>().0.try_into().unwrap();
    let (fx, fy) = ((qx & 3) as usize, (qy & 3) as usize);
    match w {
        16 => luma::<16>(s, stride, h, fx, fy, o),
        8 => luma::<8>(s, stride, h, fx, fy, o),
        _ => luma::<4>(s, stride, h, fx, fy, o),
    }
    if mono {
        return;
    }
    // Colours have half the pixels, so the same numbers are eighths.
    let (fx, fy) = ((qx & 7) as u16, (qy & 7) as u16);
    for (plane, o) in r.c.iter().zip(&mut out.c) {
        let (s, stride) = piece(plane, pw / 2, ph / 2, (qx >> 3, qy >> 3), (w / 2 + 1, h / 2 + 1), &mut room);
        let o = o.as_chunks_mut::<8>().0;
        match w {
            16 => color::<8>(s, stride, h / 2, fx, fy, o),
            8 => color::<4>(s, stride, h / 2, fx, fy, o),
            _ => color::<2>(s, stride, h / 2, fx, fy, o),
        }
    }
}

/// How two blocks become one, or one is changed.
#[derive(Clone, Copy)]
pub struct Mix {
    pub shift: u32,
    pub weight: [i32; 2],
    pub offset: [i32; 2],
}

/// `a`, and half of `b` when there is one, into the picture.
pub fn lay(px: &mut [u8], stride: usize, a: &[u8], b: Option<&[u8]>, step: usize, (w, h): (usize, usize), mix: Option<Mix>) {
    let rows = px.chunks_mut(stride).zip(a.chunks_exact(step)).take(h);
    match (b, mix) {
        (None, None) => {
            for (p, a) in rows {
                p[..w].copy_from_slice(&a[..w]);
            }
        }
        (Some(b), None) => {
            for ((p, a), b) in rows.zip(b.chunks_exact(step)) {
                for ((p, a), b) in p[..w].iter_mut().zip(a).zip(b) {
                    *p = ((*a as u16 + *b as u16 + 1) >> 1) as u8;
                }
            }
        }
        (None, Some(m)) => {
            let half = (1 << m.shift) >> 1;
            for (p, a) in rows {
                for (p, a) in p[..w].iter_mut().zip(a) {
                    *p = (((*a as i32 * m.weight[0] + half) >> m.shift) + m.offset[0]).clamp(0, 255) as u8;
                }
            }
        }
        (Some(b), Some(m)) => {
            let offset = (m.offset[0] + m.offset[1] + 1) >> 1;
            for ((p, a), b) in rows.zip(b.chunks_exact(step)) {
                for ((p, a), b) in p[..w].iter_mut().zip(a).zip(b) {
                    let v = *a as i32 * m.weight[0] + *b as i32 * m.weight[1] + (1 << m.shift);
                    *p = ((v >> (m.shift + 1)) + offset).clamp(0, 255) as u8;
                }
            }
        }
    }
}
