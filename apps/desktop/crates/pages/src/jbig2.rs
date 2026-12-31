//! Scanned pages in black and white: signs that are written once and set many
//! times, half tones, and all the rest as it is.

use crate::ccitt::{self, Fax};
use crate::mq::{Mq, Seen};
use crate::room::Room;
use std::collections::HashMap;
use std::rc::Rc;

/// A picture may be this many bytes large.
const LARGEST: usize = 64 << 20;
/// Many small ones take room as well.
const EACH: usize = 96;
/// So many signs may be looked up at once. No page has nearly as many.
const SIGNS: usize = 1 << 18;

/// Black is one. What is beyond the last pixel of a row is always zero.
struct Bits {
    w: usize,
    h: usize,
    long: usize,
    data: Vec<u8>,
    _room: Room,
}

impl Bits {
    fn new(w: usize, h: usize) -> Option<Bits> {
        let long = w.div_ceil(8);
        let all = long.checked_mul(h).filter(|n| *n <= LARGEST && w.max(h) <= 1 << 24)?;
        Some(Bits { w, h, long, _room: Room::of(all + EACH)?, data: vec![0; all] })
    }

    fn row(&self, y: i64) -> &[u8] {
        if (0..self.h as i64).contains(&y) { &self.data[y as usize * self.long..][..self.long] } else { &[] }
    }

    fn get(&self, x: i64, y: i64) -> u32 {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return 0;
        }
        bit(&self.data[y as usize * self.long..], x as usize)
    }

    fn set(&mut self, x: usize, y: usize) {
        self.data[y * self.long + x / 8] |= 0x80 >> (x % 8);
    }

    fn fill(&mut self, black: bool) {
        self.data.fill(if black { 0xff } else { 0 });
        self.tidy();
    }

    fn tidy(&mut self) {
        if self.w % 8 != 0 {
            let keep = !(0xffu8 >> (self.w % 8));
            self.data.iter_mut().skip(self.long - 1).step_by(self.long).for_each(|b| *b &= keep);
        }
    }

    fn part(&self, x: i64, y: i64, w: usize, h: usize) -> Option<Bits> {
        let mut out = Bits::new(w, h)?;
        out.put(self, -x, -y, 0);
        Some(out)
    }

    /// Sets another one onto this one: or, and, xor, the same, instead.
    fn put(&mut self, o: &Bits, x: i64, y: i64, how: u8) {
        let (x0, x1) = (x.max(0), x.saturating_add(o.w as i64).min(self.w as i64));
        let (y0, y1) = (y.max(0), y.saturating_add(o.h as i64).min(self.h as i64));
        if x0 >= x1 {
            return;
        }
        let (i0, i1) = (x0 as usize / 8, (x1 as usize - 1) / 8);
        for ty in y0..y1 {
            let from = o.row(ty - y);
            let to = &mut self.data[ty as usize * self.long..][..self.long];
            for i in i0..=i1 {
                // The eight pixels that go here, and which of them there are.
                let at = i as i64 * 8 - x;
                let (k, s) = (at.div_euclid(8), at.rem_euclid(8) as u32);
                let get = |k: i64| if k < 0 { 0 } else { from.get(k as usize).copied().unwrap_or(0) as u32 };
                let v = ((get(k) << 8 | get(k + 1)) << s >> 8) as u8;
                let mut m = 0xffu8;
                if i == i0 {
                    m &= 0xff >> (x0 as usize % 8);
                }
                if i == i1 {
                    m &= 0xff << (7 - (x1 as usize - 1) % 8);
                }
                let d = to[i];
                let n = match how {
                    0 => d | v,
                    1 => d & v,
                    2 => d ^ v,
                    3 => !(d ^ v),
                    _ => v,
                };
                to[i] = d & !m | n & m;
            }
        }
    }
}

fn bit(row: &[u8], x: usize) -> u32 {
    row.get(x / 8).map_or(0, |b| (b >> (7 - x % 8)) as u32 & 1)
}

/// Reads whole numbers and single bits.
struct From<'a> {
    b: &'a [u8],
    /// In bits.
    at: usize,
}

impl<'a> From<'a> {
    fn bits(&mut self, n: usize) -> Option<u32> {
        if self.at + n > self.b.len() * 8 {
            return None;
        }
        let v = (self.at..self.at + n).fold(0, |v, i| v << 1 | bit(self.b, i));
        self.at += n;
        Some(v)
    }
    fn u8(&mut self) -> Option<usize> {
        self.bits(8).map(|v| v as usize)
    }
    fn u16(&mut self) -> Option<usize> {
        self.bits(16).map(|v| v as usize)
    }
    fn u32(&mut self) -> Option<usize> {
        self.bits(32).map(|v| v as usize)
    }
    fn i32(&mut self) -> Option<i64> {
        self.bits(32).map(|v| v as i32 as i64)
    }
    fn even(&mut self) {
        self.at = self.at.next_multiple_of(8);
    }
    fn rest(&self) -> &'a [u8] {
        self.b.get(self.at.div_ceil(8)..).unwrap_or_default()
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        self.even();
        let b = self.rest().get(..n)?;
        self.at += n * 8;
        Some(b)
    }
    /// Where the pixels are that may be chosen.
    fn places(&mut self, n: usize) -> Option<[(i8, i8); 4]> {
        let mut p = [(0, 0); 4];
        for p in &mut p[..n] {
            *p = (self.u8()? as u8 as i8, self.u8()? as u8 as i8);
        }
        Some(p)
    }
}

/// Stands for the end of a list of numbers.
const END: i64 = i64::MAX;

#[derive(Clone, Copy)]
enum What {
    /// From here on, with so many more bits.
    Up(i64, u8),
    /// From here downwards.
    Down(i64),
    End,
}

/// Numbers in which the more usual ones take fewer bits.
struct Table {
    /// By how many bits: the first code, how many there are, the first of them.
    by: [(u32, u32, u32); 33],
    lines: Vec<What>,
}

impl Table {
    fn new(of: &[(u8, What)]) -> Table {
        let mut t = Table { by: [(0, 0, 0); 33], lines: Vec::with_capacity(of.len()) };
        let mut code = 0u32;
        for n in 1..33 {
            code <<= 1;
            let first = t.lines.len();
            t.lines.extend(of.iter().filter(|l| l.0 as usize == n).map(|l| l.1));
            let many = (t.lines.len() - first) as u32;
            t.by[n] = (code, many, first as u32);
            code = code.wrapping_add(many);
        }
        t
    }

    fn read(&self, b: &mut From) -> Option<i64> {
        let mut code = 0u32;
        for (first, many, at) in &self.by[1..] {
            code = code << 1 | b.bits(1)?;
            let i = code.wrapping_sub(*first);
            if i < *many {
                return Some(match *self.lines.get((at + i) as usize)? {
                    What::Up(low, n) => low + b.bits(n as usize)? as i64,
                    What::Down(high) => high - b.bits(32)? as i64,
                    What::End => END,
                });
            }
        }
        None
    }

    /// One that comes with the picture.
    fn own(b: &mut From) -> Option<Table> {
        let f = b.u8()?;
        let (hp, hr) = ((f >> 1 & 7) + 1, (f >> 4 & 7) + 1);
        let (low, high) = (b.i32()?, b.i32()?);
        let mut lines = Vec::new();
        let mut at = low;
        while at < high {
            let (p, r) = (b.bits(hp)? as u8, b.bits(hr)? as u8);
            if r > 32 || lines.len() > 1 << 16 {
                return None;
            }
            lines.push((p, What::Up(at, r)));
            at += 1 << r;
        }
        lines.push((b.bits(hp)? as u8, What::Down(low - 1)));
        lines.push((b.bits(hp)? as u8, What::Up(high, 32)));
        if f & 1 == 1 {
            lines.push((b.bits(hp)? as u8, What::End));
        }
        Some(Table::new(&lines))
    }

    /// One of the fifteen that everybody has.
    fn usual(i: usize) -> Rc<Table> {
        Rc::new(Table::new(&USUAL[i - 1].split_whitespace().map(line).collect::<Vec<_>>()))
    }
}

/// How many bits its code has, how many follow, and from where it goes on.
fn line(s: &str) -> (u8, What) {
    let v: Vec<&str> = s.split(',').collect();
    let n = |i: usize| v.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let what = match v[1] {
        "end" => What::End,
        "down" => What::Down(n(2)),
        _ => What::Up(n(2), n(1) as u8),
    };
    (n(0) as u8, what)
}

const USUAL: [&str; 15] = [
    "1,4,0 2,8,16 3,16,272 3,32,65808",
    "1,0,0 2,0,1 3,0,2 4,3,3 5,6,11 6,32,75 6,end",
    "8,8,-256 1,0,0 2,0,1 3,0,2 4,3,3 5,6,11 8,down,-257 7,32,75 6,end",
    "1,0,1 2,0,2 3,0,3 4,3,4 5,6,12 5,32,76",
    "7,8,-255 1,0,1 2,0,2 3,0,3 4,3,4 5,6,12 7,down,-256 6,32,76",
    "5,10,-2048 4,9,-1024 4,8,-512 4,7,-256 5,6,-128 5,5,-64 4,5,-32 2,7,0 3,7,128 3,8,256 4,9,512 4,10,1024 6,down,-2049 6,32,2048",
    "4,9,-1024 3,8,-512 4,7,-256 5,6,-128 5,5,-64 4,5,-32 4,5,0 5,5,32 5,6,64 4,7,128 3,8,256 3,9,512 3,10,1024 5,down,-1025 5,32,2048",
    "8,3,-15 9,1,-7 8,1,-5 9,0,-3 7,0,-2 4,0,-1 2,1,0 5,0,2 6,0,3 3,4,4 6,1,20 4,4,22 4,5,38 5,6,70 5,7,134 6,7,262 7,8,390 6,10,646 9,down,-16 9,32,1670 2,end",
    "8,4,-31 9,2,-15 8,2,-11 9,1,-7 7,1,-5 4,1,-3 3,1,-1 3,1,1 5,1,3 6,1,5 3,5,7 6,2,39 4,5,43 4,6,75 5,7,139 5,8,267 6,8,523 7,9,779 6,11,1291 9,down,-32 9,32,3339 2,end",
    "7,4,-21 8,0,-5 7,0,-4 5,0,-3 2,2,-2 5,0,2 6,0,3 7,0,4 8,0,5 2,6,6 5,5,70 6,5,102 6,6,134 6,7,198 6,8,326 6,9,582 6,10,1094 7,11,2118 8,down,-22 8,32,4166 2,end",
    "1,0,1 2,1,2 4,0,4 4,1,5 5,1,7 5,2,9 6,2,13 7,2,17 7,3,21 7,4,29 7,5,45 7,6,77 7,32,141",
    "1,0,1 2,0,2 3,1,3 5,0,5 5,1,6 6,1,8 7,0,10 7,1,11 7,2,13 7,3,17 7,4,25 8,5,41 8,32,73",
    "1,0,1 3,0,2 4,0,3 5,0,4 4,1,5 3,3,7 6,1,15 6,2,17 6,3,21 6,4,29 6,5,45 7,6,77 7,32,141",
    "3,0,-2 3,0,-1 1,0,0 3,0,1 3,0,2",
    "7,4,-24 6,2,-8 5,1,-4 4,0,-2 3,0,-1 1,0,0 3,0,1 4,0,2 5,1,3 6,2,5 7,4,9 7,down,-25 7,32,25",
];

// Which number is meant, as each kind is learnt on its own.
const DH: usize = 0;
const DW: usize = 1;
const EX: usize = 2;
const AI: usize = 3;
const DT: usize = 4;
const FS: usize = 5;
const DS: usize = 6;
const IT: usize = 7;
const RI: usize = 8;
const RDW: usize = 9;
// The height of the change is 10.
const RDX: usize = 11;
const RDY: usize = 12;

/// Reads numbers in either way in which they may be written.
struct Code<'a> {
    plain: bool,
    b: From<'a>,
    mq: Mq<'a>,
    seen: Vec<[Seen; 512]>,
    ids: Vec<Seen>,
    /// How many bits tell which sign it is.
    id: usize,
}

impl<'a> Code<'a> {
    fn new(plain: bool, b: From<'a>, id: usize) -> Option<Code<'a>> {
        let mq = Mq::new(if plain { &[] } else { b.rest() });
        (id <= 24).then(|| Code { plain, b, mq, seen: vec![[0; 512]; if plain { 0 } else { 13 }], ids: vec![0; if plain { 0 } else { 1 << id }], id })
    }

    fn number(&mut self, which: usize, table: &Table) -> Option<i64> {
        if self.plain {
            return table.read(&mut self.b);
        }
        let (mq, seen) = (&mut self.mq, &mut self.seen[which]);
        if mq.dry() {
            return None;
        }
        let mut before = 1usize;
        let mut bits = |n: usize| {
            (0..n).fold(0u32, |v, _| {
                let d = mq.bit(&mut seen[before]);
                before = if before < 256 { before << 1 | d as usize } else { (before << 1 | d as usize) & 511 | 256 };
                v << 1 | d
            }) as i64
        };
        let less = bits(1) == 1;
        let mut v = None;
        for (n, from) in [(2, 0), (4, 4), (6, 20), (8, 84), (12, 340)] {
            if bits(1) == 0 {
                v = Some(bits(n) + from);
                break;
            }
        }
        let v = v.unwrap_or_else(|| bits(32) + 4436);
        Some(match (less, v) {
            (true, 0) => END,
            (true, v) => -v,
            _ => v,
        })
    }

    fn sign(&mut self, table: Option<&Table>) -> Option<usize> {
        if self.plain {
            return match table {
                Some(t) => t.read(&mut self.b).map(|v| v as usize),
                None => self.b.bits(self.id).map(|v| v as usize),
            };
        }
        let v = (0..self.id).fold(1usize, |v, _| v << 1 | self.mq.bit(&mut self.ids[v]) as usize);
        Some(v - (1 << self.id))
    }

    /// Runs something that is written with what was learnt, also if the
    /// numbers around it are not.
    fn within<T>(&mut self, long: Option<usize>, f: impl FnOnce(&mut Mq<'a>) -> T) -> Option<T> {
        match long {
            Some(n) if self.plain => Some(f(&mut Mq::new(self.b.take(n)?))),
            _ => Some(f(&mut self.mq)),
        }
    }
}

/// Which pixels around one tell what it may be: how many in its own row, in
/// the one above, how far that goes to the right, and in the one above that.
/// Then which of them may lie elsewhere, and what stands for "like above".
struct Around {
    own: u32,
    one: u32,
    right: usize,
    two: u32,
    further: usize,
    free: &'static [(u32, (i8, i8))],
    same: usize,
}

const AROUND: [Around; 4] = [
    Around { own: 4, one: 7, right: 3, two: 5, further: 2, free: &[(4, (3, -1)), (10, (-3, -1)), (11, (2, -2)), (15, (-2, -2))], same: 0x9b25 },
    Around { own: 3, one: 6, right: 3, two: 4, further: 2, free: &[(3, (3, -1))], same: 0x0795 },
    Around { own: 2, one: 5, right: 2, two: 3, further: 1, free: &[(2, (2, -1))], same: 0x00e5 },
    Around { own: 4, one: 6, right: 2, two: 0, further: 0, free: &[(4, (2, -1))], same: 0x0195 },
];

/// Every pixel, with what is around it.
fn pixels(
    mq: &mut Mq,
    seen: &mut [Seen],
    kind: usize,
    places: &[(i8, i8); 4],
    like: bool,
    skip: Option<&Bits>,
    w: usize,
    h: usize,
    over: &dyn Fn() -> bool,
) -> Option<Bits> {
    let mut out = Bits::new(w, h)?;
    let a = &AROUND[kind];
    let free: Vec<(u32, (i64, i64))> = a.free.iter().zip(places).filter(|(f, p)| f.1 != **p).map(|(f, p)| (f.0, (p.0 as i64, p.1 as i64))).collect();
    let (to1, to2) = (a.own, a.own + a.one);
    // What moves on with each pixel; the rest falls out.
    let all = 1usize << (to2 + a.two);
    let keep = (all - 1) & !(1 | 1 << to1 | 1 << to2);
    let fixed = free.iter().fold(all - 1, |m, f| m & !(1 << f.0));
    let mut same = false;
    for y in 0..h {
        if y % 16 == 0 && (over() || mq.dry()) {
            break;
        }
        if like {
            same ^= mq.bit(&mut seen[a.same]) == 1;
            if same {
                if y > 0 {
                    out.data.copy_within((y - 1) * out.long..y * out.long, y * out.long);
                }
                continue;
            }
        }
        let (above, now) = out.data.split_at_mut(y * out.long);
        let long = out.long;
        let up = |n: usize| if y >= n { &above[(y - n) * long..][..long] } else { &[][..] };
        let (one, two) = (up(1), up(2));
        let mut c = (0..a.right).fold(0, |c, x| c << 1 | (bit(one, x) as usize) << to1);
        if a.two > 0 {
            c |= (0..a.further).fold(0, |c, x| c << 1 | (bit(two, x) as usize) << to2);
        }
        let now = &mut now[..long];
        c <<= 1;
        for x in 0..w {
            c |= (bit(one, x + a.right) as usize) << to1;
            if a.two > 0 {
                c |= (bit(two, x + a.further) as usize) << to2;
            }
            let mut v = 0;
            if skip.is_none_or(|s| s.get(x as i64, y as i64) == 0) {
                let mut full = c;
                if !free.is_empty() {
                    full &= fixed;
                    for (k, (dx, dy)) in &free {
                        let (fx, fy) = (x as i64 + dx, y as i64 + dy);
                        let p = if fx < 0 || fx >= w as i64 || fy < 0 || *dy > 0 {
                            0
                        } else if *dy == 0 {
                            bit(now, fx as usize)
                        } else {
                            bit(&above[fy as usize * long..], fx as usize)
                        };
                        full |= (p as usize) << k;
                    }
                }
                v = mq.bit(&mut seen[full]) as usize;
            }
            now[x / 8] |= (v as u8) << (7 - x % 8);
            c = c << 1 & keep | v;
        }
    }
    Some(out)
}

/// How another picture becomes this one, with small changes.
struct Change<'t> {
    kind: usize,
    like: bool,
    places: [(i8, i8); 4],
    from: &'t Bits,
    dx: i64,
    dy: i64,
}

fn change(mq: &mut Mq, seen: &mut [Seen], c: &Change, w: usize, h: usize, over: &dyn Fn() -> bool) -> Option<Bits> {
    let mut out = Bits::new(w, h)?;
    let [p, q] = [c.places[0], c.places[1]].map(|p| (p.0 as i64, p.1 as i64));
    let mut same = false;
    for y in 0..h as i64 {
        if y % 16 == 0 && (over() || mq.dry()) {
            break;
        }
        if c.like {
            same ^= mq.bit(&mut seen[if c.kind == 0 { 0x100 } else { 0x80 }]) == 1;
        }
        for x in 0..w as i64 {
            let old = |ox: i64, oy: i64| c.from.get(x - c.dx + ox, y - c.dy + oy);
            if same {
                let v = old(0, 0);
                if (-1..2).all(|oy| (-1..2).all(|ox| old(ox, oy) == v)) {
                    if v == 1 {
                        out.set(x as usize, y as usize);
                    }
                    continue;
                }
            }
            let new = |ox: i64, oy: i64| out.get(x + ox, y + oy);
            let all = if c.kind == 0 {
                let a = new(-1, 0) | new(1, -1) << 1 | new(0, -1) << 2 | new(p.0, p.1) << 3;
                let b = old(1, 1) << 4 | old(0, 1) << 5 | old(-1, 1) << 6 | old(1, 0) << 7 | old(0, 0) << 8 | old(-1, 0) << 9;
                a | b | old(1, -1) << 10 | old(0, -1) << 11 | old(q.0, q.1) << 12
            } else {
                let a = new(-1, 0) | new(1, -1) << 1 | new(0, -1) << 2 | new(-1, -1) << 3;
                a | old(1, 1) << 4 | old(0, 1) << 5 | old(1, 0) << 6 | old(0, 0) << 7 | old(-1, 0) << 8 | old(0, -1) << 9
            };
            if mq.bit(&mut seen[all as usize]) == 1 {
                out.set(x as usize, y as usize);
            }
        }
    }
    Some(out)
}

/// As a fax sends it. Also tells how many bytes that took.
fn faxed(b: &[u8], w: usize, h: usize, over: &dyn Fn() -> bool) -> Option<(Bits, usize)> {
    let mut out = Bits::new(w, h)?;
    let mut fax = Fax::new(b, w);
    let (mut above, mut now) = (Vec::new(), Vec::new());
    for y in 0..h {
        if (y % 16 == 0 && over()) || !fax.row(&above, &mut now) {
            break;
        }
        ccitt::paint(&now, w, &mut out.data[y * out.long..][..out.long]);
        std::mem::swap(&mut above, &mut now);
    }
    Some((out, fax.took()))
}

/// Signs that are set in lines.
struct Text {
    w: usize,
    h: usize,
    count: usize,
    changed: bool,
    /// How many rows a line has, as a power of two.
    rows: usize,
    black: bool,
    how: u8,
    turned: bool,
    corner: usize,
    apart: i64,
    kind: usize,
    places: [(i8, i8); 4],
    /// Beginning, distance, line, the four changes, and how long they are.
    tables: Vec<Rc<Table>>,
    codes: Option<Table>,
}

fn text(code: &mut Code, learnt: &mut [Seen], t: &Text, signs: &[Rc<Bits>], over: &dyn Fn() -> bool) -> Option<Bits> {
    let mut out = Bits::new(t.w, t.h)?;
    if t.black {
        out.fill(true);
    }
    let rows = 1i64 << t.rows;
    let mut line = -code.number(DT, &t.tables[2])?.checked_mul(rows)?;
    let (mut first, mut n) = (0i64, 0);
    while n < t.count {
        line = line.checked_add(code.number(DT, &t.tables[2])?.checked_mul(rows)?)?;
        first = first.checked_add(code.number(FS, &t.tables[0])?)?;
        let mut at = first;
        let mut begins = true;
        loop {
            if !begins {
                let d = match code.number(DS, &t.tables[1]) {
                    None if n < t.count => return None,
                    None | Some(END) => break,
                    Some(d) => d,
                };
                at = at.checked_add(d)?.checked_add(t.apart)?;
            }
            // Some do not tell the end of the last line.
            if n >= t.count {
                break;
            }
            begins = false;
            let within = match (t.rows, code.plain) {
                (0, _) => 0,
                (r, true) => code.b.bits(r)? as i64,
                _ => code.number(IT, &t.tables[0])?,
            };
            let y = line.checked_add(within)?;
            let id = code.sign(t.codes.as_ref())?;
            let mut sign = signs.get(id)?.clone();
            let changed = t.changed && if code.plain { code.b.bits(1)? == 1 } else { code.number(RI, &t.tables[0])? == 1 };
            if changed {
                let mut d = [0; 4];
                for (k, d) in d.iter_mut().enumerate() {
                    *d = code.number(RDW + k, &t.tables[3 + k])?;
                }
                let long = if code.plain { Some(code.number(0, &t.tables[7])? as usize) } else { None };
                let (w, h) = (usize::try_from(d[0].checked_add(sign.w as i64)?).ok()?, usize::try_from(d[1].checked_add(sign.h as i64)?).ok()?);
                let c = Change { kind: t.kind, like: false, places: t.places, from: &sign, dx: (d[0] >> 1) + d[2], dy: (d[1] >> 1) + d[3] };
                let new = code.within(long, |mq| change(mq, learnt, &c, w, h, over))??;
                sign = Rc::new(new);
            }
            let (w, h) = (sign.w as i64, sign.h as i64);
            // 0 is the lower left corner, 1 the upper left, 2 and 3 are right.
            let (right, low) = (t.corner >= 2, t.corner % 2 == 0);
            let by = if t.turned { h - 1 } else { w - 1 };
            let late = if t.turned { low } else { right };
            if late {
                at = at.checked_add(by)?;
            }
            let (x, y) = if t.turned { (y, at) } else { (at, y) };
            out.put(&sign, if right { x - w + 1 } else { x }, if low { y - h + 1 } else { y }, t.how);
            if !late {
                at = at.checked_add(by)?;
            }
            n += 1;
            if (n % 64 == 0 || sign.data.len() > 1 << 12) && over() {
                return None;
            }
        }
        if over() {
            return None;
        }
    }
    Some(out)
}

/// What is kept for later parts.
#[derive(Default)]
struct Kept {
    signs: HashMap<usize, Vec<Rc<Bits>>>,
    /// What was learnt with them.
    learnt: HashMap<usize, (Vec<Seen>, Vec<Seen>)>,
    /// For the lists of these and the tables.
    room: Room,
    patterns: HashMap<usize, Vec<Bits>>,
    pictures: HashMap<usize, Bits>,
    tables: HashMap<usize, Rc<Table>>,
}

struct Region {
    w: usize,
    h: usize,
    x: i64,
    y: i64,
    how: u8,
}

fn region(b: &mut From) -> Option<Region> {
    Some(Region { w: b.u32()?, h: b.u32()?, x: b.i32()?, y: b.i32()?, how: (b.u8()? & 7) as u8 })
}

fn bits_for(n: usize) -> usize {
    (usize::BITS - n.saturating_sub(1).leading_zeros()) as usize
}

/// Chooses the tables: one of those everybody has, or the next that came along.
struct Choose<'k> {
    own: std::vec::IntoIter<&'k Rc<Table>>,
}

impl Choose<'_> {
    fn one(&mut self, v: usize, usual: &[usize]) -> Option<Rc<Table>> {
        match usual.get(v) {
            Some(i) => Some(Table::usual(*i)),
            None => self.own.next().cloned(),
        }
    }
}

impl Kept {
    fn choose(&self, refs: &[usize]) -> Choose<'_> {
        Choose { own: refs.iter().filter_map(|r| self.tables.get(r)).collect::<Vec<_>>().into_iter() }
    }

    fn all_signs(&self, refs: &[usize]) -> Option<Vec<Rc<Bits>>> {
        let lists = || refs.iter().filter_map(|r| self.signs.get(r));
        (lists().map(Vec::len).sum::<usize>() <= SIGNS).then(|| lists().flatten().cloned().collect())
    }

    fn dictionary(&mut self, id: usize, refs: &[usize], mut b: From, over: &dyn Fn() -> bool) -> Option<()> {
        let f = b.u16()?;
        let (plain, changed) = (f & 1 == 1, f & 2 == 2);
        let mut own = self.choose(refs);
        let mut tables = Vec::new();
        if plain {
            tables.push(own.one(f >> 2 & 3, &[4, 5])?);
            tables.push(own.one(f >> 4 & 3, &[2, 3])?);
            tables.push(own.one(f >> 6 & 1, &[1])?);
            tables.push(own.one(f >> 7 & 1, &[1])?);
        } else {
            // They are not looked at.
            tables.resize(4, Table::usual(1));
        }
        let (kind, kind2) = (f >> 10 & 3, f >> 12 & 1);
        let places = if plain { AT[kind] } else { b.places(AROUND[kind].free.len())? };
        let places2 = if changed && kind2 == 0 { b.places(2)? } else { [(0, 0); 4] };
        let (out, new) = (b.u32()?, b.u32()?);
        let mut signs = self.all_signs(refs)?;
        let old = signs.len();
        let all = old.checked_add(new)?;
        if new > SIGNS || out > all {
            return None;
        }
        let (mut learnt, mut learnt2) = (vec![0; 1 << 16], vec![0; 1 << 13]);
        if f & 0x100 != 0
            && let Some(l) = refs.iter().rev().find_map(|r| self.learnt.get(r))
        {
            (learnt, learnt2) = l.clone();
        }
        let mut code = Code::new(plain, b, bits_for(all).max(plain as usize))?;
        let mut set = Text {
            w: 0,
            h: 0,
            count: 0,
            changed: true,
            rows: 0,
            black: false,
            how: 0,
            turned: false,
            corner: 1,
            apart: 0,
            kind: kind2,
            places: places2,
            tables: if changed { [6, 8, 11, 15, 15, 15, 15, 1].map(Table::usual).to_vec() } else { Vec::new() },
            codes: None,
        };
        let mut high = 0i64;
        let mut used = 0usize;
        while signs.len() < all {
            if over() {
                return None;
            }
            high = high.checked_add(code.number(DH, &tables[0])?)?;
            let h = usize::try_from(high).ok()?;
            let (mut w, mut total) = (0i64, 0usize);
            let mut widths = Vec::new();
            loop {
                let d = code.number(DW, &tables[1])?;
                if d == END {
                    break;
                }
                if signs.len() + widths.len() >= all {
                    return None;
                }
                w = w.checked_add(d)?;
                let wide = usize::try_from(w).ok()?;
                total = total.checked_add(wide)?;
                used = used.checked_add(wide.div_ceil(8).checked_mul(h)?)?;
                if used > LARGEST {
                    return None;
                }
                if plain && !changed {
                    widths.push(wide);
                    continue;
                }
                let sign = if !changed {
                    pixels(&mut code.mq, &mut learnt, kind, &places, false, None, wide, h, over)?
                } else {
                    match code.number(AI, &tables[3])? {
                        1 => {
                            let from = code.sign(None)?;
                            let (dx, dy) = (code.number(RDX, &set.tables[5])?, code.number(RDY, &set.tables[6])?);
                            let long = if plain { Some(code.number(0, &set.tables[7])? as usize) } else { None };
                            let c = Change { kind: kind2, like: false, places: places2, from: signs.get(from)?, dx, dy };
                            code.within(long, |mq| change(mq, &mut learnt2, &c, wide, h, over))??
                        }
                        n => {
                            (set.w, set.h, set.count) = (wide, h, usize::try_from(n).ok()?);
                            text(&mut code, &mut learnt2, &set, &signs, over)?
                        }
                    }
                };
                signs.push(Rc::new(sign));
            }
            if plain && !changed {
                // All of one height are next to each other in one picture.
                let long = code.number(0, &tables[2])? as usize;
                let row = if long == 0 {
                    let mut p = Bits::new(total, h)?;
                    p.data.copy_from_slice(code.b.take(p.long * h)?);
                    p.tidy();
                    p
                } else {
                    faxed(code.b.take(long)?, total, h, over)?.0
                };
                let mut x = 0;
                for w in widths {
                    signs.push(Rc::new(row.part(x, 0, w, h)?));
                    x += w as i64;
                }
            }
        }
        // Not all of them are for others.
        let one = Table::usual(1);
        let mut give = Vec::with_capacity(out);
        let (mut i, mut yes, mut none) = (0, false, 0);
        while i < all {
            let n = usize::try_from(code.number(EX, &one)?).ok()?;
            none = if n == 0 { none + 1 } else { 0 };
            if n > all - i || none > 4 {
                return None;
            }
            if yes {
                give.extend_from_slice(&signs[i..i + n]);
            }
            i += n;
            yes = !yes;
        }
        self.room.more(EACH + give.len() * size_of::<Rc<Bits>>())?;
        if f & 0x200 != 0 {
            self.room.more(learnt.len() + learnt2.len())?;
            self.learnt.insert(id, (learnt, learnt2));
        }
        self.signs.insert(id, give);
        Some(())
    }

    fn text(&self, refs: &[usize], r: &Region, mut b: From, over: &dyn Fn() -> bool) -> Option<Bits> {
        let f = b.u16()?;
        let (plain, changed) = (f & 1 == 1, f & 2 == 2);
        let mut own = self.choose(refs);
        let mut tables = Vec::new();
        if plain {
            let h = b.u16()?;
            for (at, usual) in [(0, &[6, 7][..]), (2, &[8, 9, 10]), (4, &[11, 12, 13]), (6, &[14, 15]), (8, &[14, 15]), (10, &[14, 15]), (12, &[14, 15])] {
                tables.push(own.one(h >> at & 3, usual)?);
            }
            tables.push(own.one(h >> 14 & 1, &[1])?);
        } else {
            tables.resize(8, Table::usual(1));
        }
        let kind = f >> 15 & 1;
        let places = if changed && kind == 0 { b.places(2)? } else { [(0, 0); 4] };
        let count = b.u32()?;
        let signs = self.all_signs(refs)?;
        let mut codes = None;
        if plain {
            // How long the code of each sign is, itself written with codes.
            let mut runs = Vec::new();
            for i in 0..35 {
                runs.push((b.bits(4)? as u8, What::Up(i, 0)));
            }
            let runs = Table::new(&runs);
            let mut all: Vec<(u8, What)> = Vec::new();
            while all.len() < signs.len() {
                let (n, v) = match runs.read(&mut b)? {
                    32 => (b.bits(2)? + 3, all.last()?.0),
                    33 => (b.bits(3)? + 3, 0),
                    34 => (b.bits(7)? + 11, 0),
                    v => (1, v as u8),
                };
                (0..n).for_each(|_| all.push((v, What::Up(all.len() as i64, 0))));
            }
            b.even();
            codes = Some(Table::new(&all));
        }
        let apart = (f >> 10 & 31) as i64;
        let t = Text {
            w: r.w,
            h: r.h,
            count,
            changed,
            rows: f >> 2 & 3,
            black: f >> 9 & 1 == 1,
            how: (f >> 7 & 3) as u8,
            turned: f >> 6 & 1 == 1,
            corner: f >> 4 & 3,
            apart: if apart > 15 { apart - 32 } else { apart },
            kind,
            places,
            tables,
            codes,
        };
        text(&mut Code::new(plain, b, bits_for(signs.len()))?, &mut vec![0; 1 << 13], &t, &signs, over)
    }

    fn halftone(&self, refs: &[usize], r: &Region, mut b: From, over: &dyn Fn() -> bool) -> Option<Bits> {
        let f = b.u8()?;
        let (fax, kind) = (f & 1 == 1, f >> 1 & 3);
        let (gw, gh, gx, gy) = (b.u32()?, b.u32()?, b.i32()?, b.i32()?);
        let (rx, ry) = (b.u16()? as i64, b.u16()? as i64);
        let patterns = refs.iter().find_map(|r| self.patterns.get(r))?;
        let first = patterns.first()?;
        let mut out = Bits::new(r.w, r.h)?;
        if f & 0x80 != 0 {
            out.fill(true);
        }
        if gw.checked_mul(gh)? > 1 << 26 || gw.max(gh) > 1 << 24 {
            return None;
        }
        let place = |m: usize, n: usize| {
            let (m, n) = (m as i64, n as i64);
            ((gx + m * ry + n * rx) >> 8, (gy + m * rx - n * ry) >> 8)
        };
        let mut skip = None;
        if f & 8 != 0 {
            let mut s = Bits::new(gw, gh)?;
            for m in 0..gh {
                if over() {
                    return None;
                }
                for n in 0..gw {
                    let (x, y) = place(m, n);
                    if x + first.w as i64 <= 0 || x >= r.w as i64 || y + first.h as i64 <= 0 || y >= r.h as i64 {
                        s.set(n, m);
                    }
                }
            }
            skip = Some(s);
        }
        // How dark each is, bit by bit, each told by whether it is as the last.
        let mut mq = Mq::new(b.rest());
        let mut learnt = vec![0; 1 << 16];
        let mut places = AT[kind];
        places[0] = if kind <= 1 { (3, -1) } else { (2, -1) };
        let mut planes: Vec<Bits> = Vec::new();
        for _ in 0..bits_for(patterns.len()) {
            let mut p = if fax {
                let (p, n) = faxed(b.rest(), gw, gh, over)?;
                b.take(n)?;
                p
            } else {
                pixels(&mut mq, &mut learnt, kind, &places, false, skip.as_ref(), gw, gh, over)?
            };
            if let Some(l) = planes.last() {
                p.data.iter_mut().zip(&l.data).for_each(|(p, l)| *p ^= l);
            }
            planes.push(p);
        }
        for m in 0..gh {
            for n in 0..gw {
                if n % 1024 == 0 && over() {
                    return None;
                }
                let v = planes.iter().fold(0, |v, p| v << 1 | p.get(n as i64, m as i64) as usize);
                let (x, y) = place(m, n);
                out.put(&patterns[v.min(patterns.len() - 1)], x, y, (f >> 4 & 7) as u8);
            }
        }
        Some(out)
    }

    fn pattern(&mut self, id: usize, mut b: From, over: &dyn Fn() -> bool) -> Option<()> {
        let f = b.u8()?;
        let (w, h, most) = (b.u8()?, b.u8()?, b.u32()?);
        let kind = f >> 1 & 3;
        // Patterns of no size would take no data, however many there are.
        if w == 0 || h == 0 || most >= 1 << 16 {
            return None;
        }
        let all = (most + 1) * w;
        let row = if f & 1 == 1 {
            faxed(b.rest(), all, h, over)?.0
        } else {
            let mut places = AT[kind];
            places[0] = ((w as u8 as i8).wrapping_neg(), 0);
            pixels(&mut Mq::new(b.rest()), &mut vec![0; 1 << 16], kind, &places, false, None, all, h, over)?
        };
        let list = (0..=most).map(|i| row.part((i * w) as i64, 0, w, h)).collect::<Option<Vec<_>>>()?;
        self.patterns.insert(id, list);
        Some(())
    }
}

/// Where the pixels lie that may be chosen, if nobody chose.
const AT: [[(i8, i8); 4]; 4] =
    [[(3, -1), (-3, -1), (2, -2), (-2, -2)], [(3, -1), (0, 0), (0, 0), (0, 0)], [(2, -1), (0, 0), (0, 0), (0, 0)], [(2, -1), (0, 0), (0, 0), (0, 0)]];

/// One part after another, until one cannot be read.
fn parts(b: &[u8], kept: &mut Kept, page: &mut Option<Bits>, (w, h): (usize, usize), over: &dyn Fn() -> bool) -> Option<()> {
    let mut b = From { b, at: 0 };
    while !b.rest().is_empty() && !over() {
        let (id, f, n) = (b.u32()?, b.u8()?, b.u8()?);
        let mut many = n >> 5;
        if many == 7 {
            many = (n & 31) << 24 | b.bits(24)? as usize;
            b.take((many + 8) / 8)?;
        }
        if many > b.rest().len().min(1 << 16) {
            return None;
        }
        let long = if id <= 256 {
            8
        } else if id <= 65536 {
            16
        } else {
            32
        };
        let refs = (0..many).map(|_| b.bits(long).map(|v| v as usize)).collect::<Option<Vec<_>>>()?;
        b.bits(if f & 0x40 != 0 { 32 } else { 8 })?;
        let mut size = b.u32()?;
        let kind = f & 63;
        let mut rows = None;
        if size == 0xffff_ffff {
            // Its end has to be found, and tells how many rows there are.
            let d = b.rest();
            let end: [u8; 2] = if d.get(17)? & 1 == 1 { [0, 0] } else { [0xff, 0xac] };
            let i = d.get(18..)?.windows(2).position(|w| w == end)? + 20;
            rows = Some(From { b: d, at: i * 8 }.u32()?);
            size = i + 4;
        }
        // The last one may be cut off.
        let mut d = From { b: b.take(size.min(b.rest().len()))?, at: 0 };
        let made = match kind {
            // What cannot be read is left out, and the others go on.
            0 => {
                kept.dictionary(id, &refs, d, over);
                continue;
            }
            16 => {
                kept.pattern(id, d, over);
                continue;
            }
            53 => {
                if let Some(t) = Table::own(&mut d)
                    && kept.room.more(EACH * 8 + t.lines.len() * size_of::<What>()).is_some()
                {
                    kept.tables.insert(id, Rc::new(t));
                }
                continue;
            }
            48 => {
                let (pw, mut ph) = (d.u32()?, d.u32()?);
                d.take(8)?;
                let f = d.u8()?;
                if ph == 0xffff_ffff {
                    ph = h;
                }
                let mut all = Bits::new(pw, ph)?;
                all.fill(f & 4 != 0);
                *page = Some(all);
                continue;
            }
            4 | 6 | 7 => region(&mut d).and_then(|r| kept.text(&refs, &r, d, over).map(|p| (r, p))),
            20 | 22 | 23 => region(&mut d).and_then(|r| kept.halftone(&refs, &r, d, over).map(|p| (r, p))),
            36 | 38 | 39 => (|| {
                let mut r = region(&mut d)?;
                r.h = rows.unwrap_or(r.h).min(r.h);
                let f = d.u8()?;
                let kind = f >> 1 & 3;
                let p = if f & 1 == 1 {
                    faxed(d.rest(), r.w, r.h, over)?.0
                } else {
                    let places = d.places(AROUND[kind].free.len())?;
                    pixels(&mut Mq::new(d.rest()), &mut vec![0; 1 << 16], kind, &places, f & 8 != 0, None, r.w, r.h, over)?
                };
                Some((r, p))
            })(),
            40 | 42 | 43 => (|| {
                let r = region(&mut d)?;
                let f = d.u8()?;
                let places = if f & 1 == 0 { d.places(2)? } else { [(0, 0); 4] };
                let old = refs.iter().find_map(|r| kept.pictures.remove(r));
                let old = match old {
                    Some(o) => o,
                    None => page.as_ref()?.part(r.x, r.y, r.w, r.h)?,
                };
                let c = Change { kind: f & 1, like: f & 2 != 0, places, from: &old, dx: 0, dy: 0 };
                let p = change(&mut Mq::new(d.rest()), &mut vec![0; 1 << 13], &c, r.w, r.h, over)?;
                Some((r, p))
            })(),
            51 => break,
            _ => continue,
        };
        let Some((r, p)) = made else {
            continue;
        };
        if matches!(kind, 4 | 20 | 36 | 40) {
            kept.pictures.insert(id, p);
            continue;
        }
        if page.is_none() {
            *page = Some(Bits::new(w, h)?);
        }
        if let Some(page) = page {
            page.put(&p, r.x, r.y, r.how);
        }
    }
    Some(())
}

/// The whole picture, a bit for a pixel, with black as zero as a PDF has it.
pub fn read(shared: &[u8], data: &[u8], w: usize, h: usize, over: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let mut kept = Kept::default();
    let mut page = None;
    parts(shared, &mut kept, &mut page, (w, h), over);
    parts(data, &mut kept, &mut page, (w, h), over);
    let mut all = page?;
    drop(kept);
    if (all.w, all.h) != (w, h) {
        all = all.part(0, 0, w, h)?;
    }
    all.data.iter_mut().for_each(|b| *b = !*b);
    Some(all.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_tables_leave_no_code_unused() {
        for (i, t) in USUAL.iter().enumerate() {
            let lines: Vec<(u8, What)> = t.split_whitespace().map(line).collect();
            assert_eq!(lines.iter().map(|l| 1u32 << (16 - l.0)).sum::<u32>(), 1 << 16, "table {}", i + 1);
            // Where one ends the next begins.
            let ups: Vec<(i64, u8)> = lines.iter().filter_map(|l| if let What::Up(a, n) = l.1 { Some((a, n)) } else { None }).collect();
            assert!(ups.windows(2).all(|p| p[0].0 + (1 << p[0].1) == p[1].0), "table {}", i + 1);
        }
    }

    #[test]
    fn patterns_have_a_size() {
        let read = |w, h, most: u32| {
            let d = [&[0, w, h][..], &most.to_be_bytes(), &[0; 64]].concat();
            Kept::default().pattern(1, From { b: &d, at: 0 }, &|| false)
        };
        assert!(read(4, 4, 3).is_some());
        assert!(read(0, 4, 3).is_none() && read(4, 0, 0xffff).is_none() && read(4, 4, u32::MAX).is_none());
    }

    #[test]
    fn sets_one_picture_onto_another_anywhere() {
        let mut o = Bits::new(11, 3).unwrap();
        for (x, y) in [(0, 0), (10, 0), (4, 1), (10, 2)] {
            o.set(x, y);
        }
        for how in 0..5 {
            for x in -13..22 {
                let mut to = Bits::new(19, 4).unwrap();
                (0..19).step_by(2).for_each(|x| to.set(x, 1));
                let old = to.part(0, 0, 19, 4).unwrap();
                to.put(&o, x, 1, how);
                for y in 0..4 {
                    for tx in 0..19 {
                        let inside = (0..11).contains(&(tx - x)) && (1..4).contains(&y);
                        let (d, v) = (old.get(tx, y), o.get(tx - x, y - 1));
                        let want = if inside { [d | v, d & v, d ^ v, d ^ v ^ 1, v][how as usize] } else { d };
                        assert_eq!(to.get(tx, y), want, "{how} {x}: {tx} {y}");
                    }
                }
            }
        }
    }
}
