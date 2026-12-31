//! Reads WebP, by RFC 9649.

mod plain;
#[rustfmt::skip]
mod tables;
mod vp8;

use crate::canvas::Color;
use crate::moving::{Moves, Step};
use crate::picture::{MOST_PIXELS, Picture};
use crate::shrink::{Ask, Shrink};
use crate::source::Source;

pub fn is(head: &[u8]) -> bool {
    head.len() > 20 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP"
}

fn small(s: &mut Source, n: usize) -> Option<usize> {
    Some(s.take(n)?.iter().rev().fold(0, |v, b| v << 8 | *b as usize))
}

/// What comes next in the file, and how long it is.
fn part(s: &mut Source) -> Option<([u8; 4], usize)> {
    Some((s.take(4)?.try_into().ok()?, small(s, 4)?))
}

/// The size, and whether it moves.
fn head(s: &mut Source) -> Option<(usize, usize, bool)> {
    s.seek(12)?;
    let (tag, _) = part(s)?;
    let d = s.ahead(10);
    match &tag {
        b"VP8 " => vp8::measure(d).map(|(w, h)| (w, h, false)),
        b"VP8L" => plain::measure(d).map(|(w, h)| (w, h, false)),
        b"VP8X" => {
            let moves = s.byte()? & 2 != 0;
            s.skip(3)?;
            Some((small(s, 3)? + 1, small(s, 3)? + 1, moves))
        }
        _ => None,
    }
}

pub fn measure(s: &mut Source) -> Option<(usize, usize)> {
    head(s).map(|(w, h, _)| (w, h))
}

pub fn read(s: &mut Source, ask: &Ask) -> Option<Picture> {
    if head(s)?.2 {
        let mut f = Film::new(s)?;
        return crate::moving::first(&mut f, s, ask);
    }
    s.seek(12)?;
    still(s, ask)
}

/// The picture in the parts that come next.
fn still(s: &mut Source, ask: &Ask) -> Option<Picture> {
    let mut seen = Vec::new();
    loop {
        let (tag, n) = part(s)?;
        let after = s.at() + (n + (n & 1)) as u64;
        match &tag {
            b"ALPH" => seen = s.take(n)?,
            b"VP8L" => {
                let (w, h) = plain::measure(s.ahead(5))?;
                if !ask.sane(w, h) {
                    return None;
                }
                s.skip(5)?;
                let (_, _, y0, y1) = ask.reach(w, h);
                let mut rows = plain::Rows::new(s, w, h)?;
                let mut out = Shrink::new(w, h, ask);
                let mut px = vec![0; w];
                for y in 0..y1 {
                    if rows.next(&mut px).is_none() || out.done() {
                        break;
                    }
                    if y >= y0 {
                        px.iter_mut().filter(|p| **p < 0xff000000).for_each(|p| *p = Color(*p).premul());
                        out.row(y, &px);
                    }
                }
                return Some(out.finish());
            }
            b"VP8 " => {
                let (w, h) = vp8::measure(s.ahead(10))?;
                if !ask.sane(w, h) {
                    return None;
                }
                let d = s.take(n)?;
                let frame = vp8::Frame::new(&d)?;
                let mut out = Shrink::new(w, h, ask);
                let mut from = Source::of(seen.get(1..).unwrap_or(&[]));
                let mut clear = seen.first().and_then(|k| Clear::new(&mut from, *k, w, h));
                frame.rows(ask, &mut |y, px| {
                    if let Some(c) = &mut clear {
                        c.put(y, px);
                    }
                    out.row(y, px);
                    !out.done()
                });
                return Some(out.finish());
            }
            _ => {}
        }
        s.seek(after)?;
    }
}

/// How much can be seen through a picture, which is packed by itself.
struct Clear<'a, 's> {
    from: Packed<'a, 's>,
    /// Which neighbours each one is guessed from.
    guess: u8,
    row: Vec<u8>,
    /// The row that comes next.
    y: usize,
}

enum Packed<'a, 's> {
    Plain(&'a mut Source<'s>),
    Rows(plain::Rows<'a, 's>, Vec<u32>),
}

impl<'a, 's> Clear<'a, 's> {
    fn new(s: &'a mut Source<'s>, kind: u8, w: usize, h: usize) -> Option<Clear<'a, 's>> {
        let from = match kind & 3 {
            0 => Packed::Plain(s),
            1 => Packed::Rows(plain::Rows::new(s, w, h)?, vec![0; w]),
            _ => return None,
        };
        Some(Clear { from, guess: kind >> 2 & 3, row: vec![0; w], y: 0 })
    }

    fn put(&mut self, y: usize, px: &mut [u32]) {
        while self.y <= y {
            if self.next().is_none() {
                return;
            }
        }
        px.iter_mut().zip(&self.row).filter(|(_, a)| **a < 255).for_each(|(p, a)| *p = Color(*p & 0xffffff | (*a as u32) << 24).premul());
    }

    fn next(&mut self) -> Option<()> {
        let w = self.row.len();
        let new: Vec<u8> = match &mut self.from {
            Packed::Plain(s) => s.take(w)?,
            Packed::Rows(r, px) => {
                r.next(px)?;
                px.iter().map(|p| (p >> 8) as u8).collect()
            }
        };
        let first = self.y == 0;
        self.y += 1;
        let up = std::mem::replace(&mut self.row, new);
        let row = &mut self.row;
        match self.guess {
            0 => {}
            2 if !first => row.iter_mut().zip(&up).for_each(|(o, u)| *o = o.wrapping_add(*u)),
            3 if !first => {
                let (mut l, mut c) = (up[0] as i32, up[0] as i32);
                for (o, u) in row.iter_mut().zip(&up) {
                    let u = *u as i32;
                    *o = o.wrapping_add((l + u - c).clamp(0, 255) as u8);
                    (l, c) = (*o as i32, u);
                }
            }
            _ => {
                let mut l = if first { 0 } else { up[0] };
                for o in row {
                    *o = o.wrapping_add(l);
                    l = *o;
                }
            }
        }
        Some(())
    }
}

/// One that moves.
pub struct Film {
    size: (usize, usize),
    /// Where the next step begins.
    at: u64,
}

impl Film {
    pub fn new(s: &mut Source) -> Option<Film> {
        let (w, h, moves) = head(s)?;
        (moves && w * h <= MOST_PIXELS).then_some(Film { size: (w, h), at: 30 })
    }
}

impl Moves for Film {
    fn size(&self) -> (usize, usize) {
        self.size
    }

    fn begin(&mut self) {
        self.at = 30;
    }

    fn next(&mut self, s: &mut Source, ask: &mut dyn FnMut(usize, usize) -> Ask) -> Option<Step> {
        loop {
            s.seek(self.at)?;
            let (tag, n) = part(s)?;
            self.at = s.at() + (n + (n & 1)) as u64;
            if &tag != b"ANMF" {
                continue;
            }
            let (x, y) = (small(s, 3)? * 2, small(s, 3)? * 2);
            let (w, h) = (small(s, 3)? + 1, small(s, 3)? + 1);
            let millis = small(s, 3)? as u32;
            let how = s.byte()?;
            let picture = still(s, &ask(w, h))?;
            return Some(Step { x, y, w, h, picture, millis, over: how & 2 == 0, clear: how & 1 != 0, back: false });
        }
    }
}
