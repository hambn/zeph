//! Reads GIF, the pictures in it one after another.

use crate::moving::{Moves, Step};
use crate::picture::{MAX_PIXELS, Picture};
use crate::shrink::{Ask, Shrink};
use crate::source::Source;

pub fn is(head: &[u8]) -> bool {
    head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")
}

/// One whose rows are not in their order is kept as a whole, if not larger.
const WOVEN: usize = 24_000_000;

fn small(s: &mut Source) -> Option<usize> {
    Some(s.byte()? as usize | (s.byte()? as usize) << 8)
}

pub fn measure(s: &mut Source) -> Option<(usize, usize)> {
    s.seek(6)?;
    Some((small(s)?, small(s)?))
}

pub fn read(s: &mut Source, ask: &Ask) -> Option<Picture> {
    crate::moving::first(&mut Film::new(s)?, s, ask)
}

pub struct Film {
    size: (usize, usize),
    colours: Vec<u32>,
    begin: u64,
    at: u64,
}

fn colours(s: &mut Source, kind: u8) -> Option<Vec<u32>> {
    let d = s.take(3 << ((kind & 7) + 1))?;
    Some(d.as_chunks::<3>().0.iter().map(|c| u32::from_be_bytes([255, c[0], c[1], c[2]])).collect())
}

impl Film {
    pub fn new(s: &mut Source) -> Option<Film> {
        let size = measure(s)?;
        let kind = s.byte()?;
        s.skip(2)?;
        let colours = if kind & 128 != 0 { colours(s, kind)? } else { Vec::new() };
        let at = s.at();
        (size.0 * size.1 > 0 && size.0 * size.1 <= MAX_PIXELS).then_some(Film { size, colours, begin: at, at })
    }
}

impl Moves for Film {
    fn size(&self) -> (usize, usize) {
        self.size
    }

    fn begin(&mut self) {
        self.at = self.begin;
    }

    fn next(&mut self, s: &mut Source, ask: &mut dyn FnMut(usize, usize) -> Ask) -> Option<Step> {
        s.seek(self.at)?;
        let (mut how, mut millis, mut clear) = (0, 0, None);
        loop {
            match s.byte()? {
                0x21 => {
                    if s.byte()? == 0xf9 && *s.ahead(1).first()? == 4 {
                        s.skip(1)?;
                        let kind = s.byte()?;
                        millis = small(s)? as u32 * 10;
                        let c = s.byte()?;
                        clear = (kind & 1 != 0).then_some(c);
                        how = kind >> 2 & 7;
                    }
                    while let n @ 1.. = s.byte()? {
                        s.skip(n as usize)?;
                    }
                }
                0x2c => break,
                _ => return None,
            }
        }
        let (x, y, w, h) = (small(s)?, small(s)?, small(s)?, small(s)?);
        let kind = s.byte()?;
        let mut table = if kind & 128 != 0 { colours(s, kind)? } else { self.colours.clone() };
        table.resize(256, 0);
        if let Some(c) = clear {
            table[c as usize] = 0;
        }
        let ask = ask(w, h);
        let woven = kind & 64 != 0;
        if !ask.sane(w, h) || (woven && w * h > WOVEN) {
            return None;
        }
        let mut out = Shrink::new(w, h, &ask);
        let mut px = vec![0; w];
        if !woven {
            let (_, _, y0, y1) = ask.reach(w, h);
            unpack(s, w, h, &mut |y, row| {
                if y >= y0 {
                    px.iter_mut().zip(row).for_each(|(o, i)| *o = table[*i as usize]);
                    out.row(y, &px);
                }
                y + 1 < y1
            })?;
        } else {
            // Every eighth row comes first, then those between.
            let mut all = vec![clear.unwrap_or(0); w * h];
            let mut order = [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(a, b)| (a..h).step_by(b));
            unpack(s, w, h, &mut |_, row| {
                order.next().is_some_and(|y| {
                    all[y * w..][..w].copy_from_slice(row);
                    true
                })
            })?;
            for (y, row) in all.chunks_exact(w).enumerate() {
                px.iter_mut().zip(row).for_each(|(o, i)| *o = table[*i as usize]);
                out.row(y, &px);
            }
        }
        self.at = s.at();
        let picture = out.finish();
        Some(Step { x, y, w, h, picture, millis, over: true, clear: how == 2, back: how == 3 })
    }
}

/// Unpack the rows of one picture until `to` has enough, and go to its end.
fn unpack(s: &mut Source, w: usize, h: usize, to: &mut dyn FnMut(usize, &[u8]) -> bool) -> Option<()> {
    let first = s.byte()? as u32;
    if !(1..=11).contains(&first) {
        return None;
    }
    let clear = 1usize << first;
    // What each code adds to an earlier one.
    let mut codes = vec![(0u16, 0u8); 4096];
    (0..clear.min(256)).for_each(|i| codes[i].1 = i as u8);
    let (mut size, mut next, mut before) = (first + 1, clear + 2, None::<usize>);
    let mut head = 0;
    let (mut hold, mut n) = (0u32, 0);
    let mut row = Vec::with_capacity(w + 4096);
    let mut turned = Vec::with_capacity(4096);
    let (mut y, mut over) = (0, false);
    loop {
        let len = s.byte().unwrap_or(0) as usize;
        if len == 0 {
            return Some(());
        }
        let piece = s.ahead(len);
        let piece = &piece[..len.min(piece.len())];
        for b in piece {
            if over {
                break;
            }
            hold |= (*b as u32) << n;
            n += 8;
            while n >= size && !over {
                let code = (hold & ((1 << size) - 1)) as usize;
                hold >>= size;
                n -= size;
                if code == clear {
                    (size, next, before) = (first + 1, clear + 2, None);
                    continue;
                }
                if code == clear + 1 || code > next || (before.is_none() && code > clear) {
                    over = true;
                    break;
                }
                turned.clear();
                let mut c = code;
                if code == next {
                    // It is the one being made now.
                    turned.push(head);
                    c = before.unwrap_or(0);
                }
                while c > clear {
                    turned.push(codes[c].1);
                    c = codes[c].0 as usize;
                }
                head = codes[c].1;
                row.push(head);
                row.extend(turned.iter().rev());
                if let Some(b) = before
                    && next < 4096
                {
                    codes[next] = (b as u16, head);
                    next += 1;
                    if next == 1 << size && size < 12 {
                        size += 1;
                    }
                }
                before = Some(code);
                let mut from = 0;
                while row.len() - from >= w {
                    if y == h || !to(y, &row[from..from + w]) {
                        over = true;
                        break;
                    }
                    (y, from) = (y + 1, from + w);
                }
                row.drain(..from);
            }
        }
        s.pass(len);
    }
}
