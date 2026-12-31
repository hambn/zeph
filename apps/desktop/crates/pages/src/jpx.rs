//! JPEG 2000: waves instead of squares. Only as much of a picture is made as
//! is seen, no larger than needed, and one strip after another.

use crate::mq::{Mq, Seen};
use crate::room::Room;
use paint::shrink::Ask;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

/// So many numbers are made at once.
const STRIP: usize = 1 << 20;
/// The longest side, the most components, and the most blocks of one piece.
const LONGEST: usize = 1 << 20;
const PARTS: usize = 16;
const BLOCKS: usize = 1 << 20;

#[derive(Clone, Default)]
struct Style {
    levels: usize,
    /// How large a block is, as powers of two.
    bw: u32,
    bh: u32,
    /// How the passes are written.
    how: u8,
    whole: bool,
    precincts: Vec<u8>,
}

impl Style {
    fn precinct(&self, r: usize) -> (u32, u32) {
        self.precincts.get(r).map_or((15, 15), |p| (*p as u32 & 15, *p as u32 >> 4))
    }
}

/// How coarse the numbers of each band are.
#[derive(Clone, Default)]
struct Steps {
    kind: u8,
    guard: u32,
    list: Vec<(u32, u32)>,
}

impl Steps {
    fn of(&self, r: usize, band: usize) -> Option<(u32, u32)> {
        match self.kind {
            1 => self.list.first().map(|s| (s.0.saturating_sub(r.saturating_sub(1) as u32), s.1)),
            _ => self.list.get(if r == 0 { 0 } else { r * 3 - 2 + band }).copied(),
        }
    }
}

/// The order in which the packets come.
#[derive(Clone, Copy)]
struct Order {
    from: (usize, usize),
    to: (usize, usize),
    layers: usize,
    kind: u8,
}

/// All that a header can say.
#[derive(Clone, Default)]
struct Head {
    order: u8,
    layers: usize,
    mix: bool,
    styles: Vec<Style>,
    steps: Vec<Steps>,
    /// Parts of the picture that are written more finely.
    lifted: Vec<u32>,
    orders: Vec<Order>,
    /// Which of them were told for one component alone.
    own: Vec<(bool, bool)>,
}

struct Part {
    bits: u32,
    signed: bool,
    dx: usize,
    dy: usize,
}

struct Piece<'a> {
    head: Option<Head>,
    data: Vec<&'a [u8]>,
}

pub struct Jpx<'a> {
    pub w: usize,
    pub h: usize,
    /// How many numbers a pixel has.
    pub n: usize,
    pub bits: usize,
    /// Cyan, magenta, yellow and black.
    pub yellow: bool,
    ycc: bool,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    tw: usize,
    th: usize,
    tx: usize,
    ty: usize,
    wide: usize,
    parts: Vec<Part>,
    head: Head,
    pieces: Vec<Piece<'a>>,
    /// Colours of which only the number is written: how many bits, and all.
    list: Vec<(u32, Vec<u32>)>,
    /// For each number of a pixel: which component, and which list.
    map: Vec<(usize, Option<usize>)>,
    /// How often it was halved.
    less: usize,
    /// What the headers of the pieces take.
    room: Room,
}

struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn n(&mut self, n: usize) -> Option<usize> {
        let v = self.b.get(self.at..self.at + n)?.iter().fold(0, |v, b| v << 8 | *b as usize);
        self.at += n;
        Some(v)
    }
}

fn up(a: usize, b: usize) -> usize {
    a.div_ceil(b)
}

impl Head {
    fn style(b: &mut In, own: bool) -> Option<Style> {
        let mut s = Style { levels: b.n(1)?, bw: b.n(1)? as u32 + 2, bh: b.n(1)? as u32 + 2, how: b.n(1)? as u8, whole: b.n(1)? == 1, precincts: Vec::new() };
        if own {
            s.precincts = (0..=s.levels).map(|_| b.n(1).map(|v| v as u8)).collect::<Option<_>>()?;
        }
        (s.levels <= 32 && s.bw <= 10 && s.bh <= 10 && s.bw + s.bh <= 12).then_some(s)
    }

    fn steps(b: &mut In) -> Option<Steps> {
        let f = b.n(1)?;
        let mut s = Steps { kind: f as u8 & 31, guard: f as u32 >> 5, list: Vec::new() };
        while b.at < b.b.len() {
            s.list.push(if s.kind == 0 { (b.n(1)? as u32 >> 3, 0) } else { b.n(2).map(|v| (v as u32 >> 11, v as u32 & 0x7ff))? });
        }
        Some(s)
    }

    fn bytes(&self) -> usize {
        let own: usize = self.steps.iter().map(|s| s.list.len() * size_of::<(u32, u32)>() + 256).sum();
        size_of::<Head>() + own + self.orders.len() * size_of::<Order>()
    }

    /// One part of a header. Those for one component alone win.
    fn read(&mut self, mark: usize, b: &[u8]) -> Option<()> {
        let mut b = In { b, at: 0 };
        let n = self.styles.len();
        let which = if n < 257 { 1 } else { 2 };
        match mark {
            0xff52 => {
                let f = b.n(1)?;
                (self.order, self.layers, self.mix) = (b.n(1)? as u8, b.n(2)?, b.n(1)? == 1);
                let s = Head::style(&mut b, f & 1 == 1)?;
                (0..n).filter(|i| !self.own[*i].0).for_each(|i| self.styles[i] = s.clone());
            }
            0xff53 => {
                let c = b.n(which)?;
                let f = b.n(1)?;
                *self.styles.get_mut(c)? = Head::style(&mut b, f & 1 == 1)?;
                self.own[c].0 = true;
            }
            0xff5c => {
                let s = Head::steps(&mut b)?;
                (0..n).filter(|i| !self.own[*i].1).for_each(|i| self.steps[i] = s.clone());
            }
            0xff5d => {
                let c = b.n(which)?;
                *self.steps.get_mut(c)? = Head::steps(&mut b)?;
                self.own[c].1 = true;
            }
            0xff5e => {
                let c = b.n(which)?;
                b.n(1)?;
                *self.lifted.get_mut(c)? = b.n(1)? as u32;
            }
            0xff5f => {
                while b.at < b.b.len() {
                    let (r0, c0, layers, r1, c1, kind) = (b.n(1)?, b.n(which)?, b.n(2)?, b.n(1)?, b.n(which)?, b.n(1)? as u8);
                    self.orders.push(Order { from: (r0, c0), to: (r1, if c1 == 0 { 256 } else { c1 }), layers, kind });
                }
            }
            // Headers of packets that lie elsewhere.
            0xff60 | 0xff61 => return None,
            _ => {}
        }
        Some(())
    }
}

impl<'a> Jpx<'a> {
    pub fn open(b: &'a [u8]) -> Option<Jpx<'a>> {
        let mut space = 0;
        let mut list = Vec::new();
        let mut map = Vec::new();
        let mut code = b;
        if b.get(..2) != Some(&[0xff, 0x4f]) {
            // Boxes, of which one holds the picture itself.
            let mut todo = vec![b];
            let mut found = None;
            while let Some(b) = todo.pop() {
                let mut r = In { b, at: 0 };
                while let (Some(n), Some(kind)) = (r.n(4), r.n(4)) {
                    let long = match n {
                        0 => b.len() - r.at,
                        1 => r.n(8)?.checked_sub(16)?,
                        n => n.checked_sub(8)?,
                    };
                    let d = &b[r.at..r.at.saturating_add(long).min(b.len())];
                    r.at += d.len();
                    let mut d = In { b: d, at: 0 };
                    match &(kind as u32).to_be_bytes() {
                        b"jp2h" => todo.push(d.b),
                        b"jp2c" => found = found.or(Some(d.b)),
                        b"colr" if space == 0 && d.b.first() == Some(&1) => {
                            d.at = 3;
                            space = d.n(4).unwrap_or(0);
                        }
                        b"pclr" => {
                            let (n, lists) = (d.n(2)?, d.n(1)?);
                            for _ in 0..lists {
                                list.push(((d.n(1)? as u32 & 127) + 1, Vec::new()));
                            }
                            for _ in 0..n {
                                for l in &mut list {
                                    l.1.push(d.n(l.0.div_ceil(8) as usize)? as u32);
                                }
                            }
                        }
                        b"cmap" => {
                            while d.at + 4 <= d.b.len() {
                                let (c, kind, l) = (d.n(2)?, d.n(1)?, d.n(1)?);
                                map.push((c, (kind == 1).then_some(l)));
                            }
                        }
                        _ => {}
                    }
                }
            }
            code = found.or_else(|| b.windows(4).position(|w| w == [0xff, 0x4f, 0xff, 0x51]).map(|i| &b[i..]))?;
        }
        let mut j = Jpx::code(code)?;
        let n = j.parts.len();
        if map.is_empty() || map.len() > PARTS || map.iter().any(|(c, l)| *c >= n || l.is_some_and(|l| l >= list.len())) {
            map = (0..n).map(|c| (c, None)).collect();
        }
        j.n = map.len();
        (j.list, j.map) = (list, map);
        j.bits = j.map.iter().map(|m| j.depth(m)).max()? as usize;
        (j.yellow, j.ycc) = (space == 12, space == 18 && j.n >= 3);
        Some(j)
    }

    fn depth(&self, m: &(usize, Option<usize>)) -> u32 {
        m.1.map_or(self.parts[m.0].bits, |l| self.list[l].0)
    }

    fn code(b: &'a [u8]) -> Option<Jpx<'a>> {
        let mut r = In { b, at: 2 };
        if r.n(2)? != 0xff51 {
            return None;
        }
        r.at += 4;
        let mut all = [0; 8];
        for v in &mut all {
            *v = r.n(4)?;
        }
        let [x1, y1, x0, y0, tw, th, tx, ty] = all;
        let n = r.n(2)?;
        if n > PARTS {
            return None;
        }
        let mut parts = Vec::new();
        for _ in 0..n {
            let (f, dx, dy) = (r.n(1)?, r.n(1)?, r.n(1)?);
            parts.push(Part { bits: (f as u32 & 127) + 1, signed: f & 128 != 0, dx, dy });
        }
        let good = x1 > x0 && y1 > y0 && tw > 0 && th > 0 && tx <= x0 && ty <= y0 && tx + tw > x0 && ty + th > y0;
        if !good || n == 0 || parts.iter().any(|p| p.dx == 0 || p.dy == 0 || p.bits > 24) || x1 - x0 > LONGEST || y1 - y0 > LONGEST || (x1 - x0) * (y1 - y0) > 1 << 30 {
            return None;
        }
        let (wide, high) = (up(x1 - tx, tw), up(y1 - ty, th));
        if wide.checked_mul(high)? > 65535 {
            return None;
        }
        let head = Head { styles: vec![Style::default(); n], steps: vec![Steps::default(); n], lifted: vec![0; n], own: vec![(false, false); n], ..Head::default() };
        let mut j = Jpx {
            w: x1 - x0,
            h: y1 - y0,
            n,
            bits: 8,
            yellow: false,
            ycc: false,
            x0,
            y0,
            x1,
            y1,
            tw,
            th,
            tx,
            ty,
            wide,
            parts,
            head,
            pieces: (0..wide * high).map(|_| Piece { head: None, data: Vec::new() }).collect(),
            list: Vec::new(),
            map: Vec::new(),
            less: 0,
            room: Room::default(),
        };
        j.rest(&mut r);
        Some(j)
    }

    /// The headers and pieces, until they end.
    fn rest(&mut self, r: &mut In<'a>) -> Option<()> {
        // Which piece it is, and where it ends.
        let mut now: Option<(usize, usize)> = None;
        loop {
            let from = r.at;
            let mark = r.n(2)?;
            match mark {
                0xff90 => {
                    r.at += 2;
                    let (i, long) = (r.n(2)?, r.n(4)?);
                    r.at += 2;
                    let end = if long == 0 { r.b.len() } else { from.checked_add(long)?.min(r.b.len()) };
                    let p = self.pieces.get_mut(i)?;
                    if p.head.is_none() {
                        self.room.more(self.head.bytes())?;
                        let mut h = self.head.clone();
                        h.own.fill((false, false));
                        // An order told for all is only for those that say nothing.
                        p.head = Some(h);
                    }
                    now = Some((i, end));
                }
                0xff93 => {
                    let (i, end) = now.take()?;
                    self.pieces[i].data.push(r.b.get(r.at..end)?);
                    r.at = end;
                }
                0xffd9 => return None,
                _ => {
                    let long = r.n(2)?.checked_sub(2)?;
                    let d = r.b.get(r.at..r.at + long)?;
                    r.at += long;
                    match now {
                        None => self.head.read(mark, d)?,
                        Some((i, _)) => {
                            let h = self.pieces[i].head.as_mut()?;
                            if mark == 0xff5f && h.orders.len() == self.head.orders.len() {
                                h.orders.clear();
                            }
                            h.read(mark, d)?;
                        }
                    }
                }
            }
        }
    }

    /// Chooses the size for what is asked.
    pub fn fit(&mut self, ask: &Ask) {
        let most = self.pieces.iter().filter_map(|p| p.head.as_ref()).flat_map(|h| &h.styles).map(|s| s.levels).min().unwrap_or(0);
        let p = ask.part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let (ow, oh) = ask.size(self.w, self.h);
        let enough = |less: usize| {
            let size = |n: usize, a: f32, b: f32| n as f32 * (b - a) / (1 << less) as f32 * 1.05;
            size(self.w, p[0], p[2]) >= ow as f32 && size(self.h, p[1], p[3]) >= oh as f32
        };
        while self.less < most.min(12) && enough(self.less + 1) {
            self.less += 1;
        }
        let k = 1 << self.less;
        (self.w, self.h) = (up(self.x1, k) - up(self.x0, k), up(self.y1, k) - up(self.y0, k));
    }

    /// The rows that are asked for, each with as many bytes for a pixel as it
    /// has numbers.
    pub fn read(&self, ask: &Ask, over: &dyn Fn() -> bool, to: &mut dyn FnMut(usize, &[u8])) -> Option<()> {
        let k = 1 << self.less;
        let (left, top) = (up(self.x0, k), up(self.y0, k));
        let (x0, x1, y0, y1) = ask.reach(self.w, self.h);
        let strip = (STRIP / ((x1 - x0) * self.parts.len()).max(1)).next_multiple_of(64).max(128);
        let mut tiles: Vec<(usize, Tile)> = Vec::new();
        let count = self.parts.len();
        let _room = Room::list::<i32>((x1 - x0) * strip.min(y1 - y0) * count)?;
        let mut raw = Vec::new();
        let mut line = vec![0u8; self.w * self.n];
        for from in (y0..y1).step_by(strip.max(1)) {
            let rows = from..(from + strip).min(y1);
            raw.clear();
            raw.resize((x1 - x0) * rows.len() * count, 0i32);
            // The pieces of which something is in this strip.
            let row = |y: usize| (((top + y) * k).saturating_sub(self.ty) / self.th).min((self.pieces.len() / self.wide).saturating_sub(1));
            let column = |x: usize| (((left + x) * k).saturating_sub(self.tx) / self.tw).min(self.wide - 1);
            let (r0, r1) = (row(rows.start).saturating_sub(1), row(rows.end - 1));
            tiles.retain(|t| t.0 / self.wide >= r0);
            for q in r0..=r1 {
                for p in column(x0).saturating_sub(1)..=column(x1 - 1) {
                    if over() {
                        return None;
                    }
                    let i = q * self.wide + p;
                    if !tiles.iter().any(|t| t.0 == i) {
                        if let Some(t) = Tile::open(self, i, over) {
                            tiles.push((i, t));
                        }
                    }
                    if let Some((_, t)) = tiles.iter().find(|t| t.0 == i) {
                        t.draw(self, [left + x0, left + x1, top + rows.start, top + rows.end], &mut raw, over);
                    }
                }
            }
            for (y, raw) in rows.clone().zip(raw.chunks_exact((x1 - x0) * count)) {
                for (o, raw) in line.chunks_exact_mut(self.n).skip(x0).zip(raw.chunks_exact(count)) {
                    for (o, m) in o.iter_mut().zip(&self.map) {
                        let v = raw[m.0];
                        let (v, bits) = match m.1.map(|l| &self.list[l]) {
                            Some((bits, l)) => (l.get(v.max(0) as usize).or(l.last()).map_or(0, |v| *v as i32), *bits),
                            None => (v, self.parts[m.0].bits),
                        };
                        *o = match bits {
                            8 => v as u8,
                            9.. => (v >> (bits - 8)) as u8,
                            _ => (v * 255 / ((1 << bits) - 1)) as u8,
                        };
                    }
                    if self.ycc {
                        let (y, b, r) = (o[0] as f32, o[1] as f32 - 128.0, o[2] as f32 - 128.0);
                        (o[0], o[1], o[2]) = ((y + 1.402 * r) as u8, (y - 0.344136 * b - 0.714136 * r) as u8, (y + 1.772 * b) as u8);
                    }
                }
                to(y, &line);
            }
        }
        Some(())
    }
}

/// Says from which layer on something counts, for many blocks at once.
struct Tree {
    /// How wide each level is, and where it begins, from the finest on.
    levels: Vec<(usize, usize)>,
    /// What is known, and whether that is all.
    nodes: Vec<(u32, bool)>,
}

impl Tree {
    fn new(mut w: usize, mut h: usize) -> Tree {
        let (mut levels, mut n) = (Vec::new(), 0);
        loop {
            levels.push((w, n));
            n += w * h;
            if w * h <= 1 {
                return Tree { levels, nodes: vec![(0, false); n] };
            }
            (w, h) = (w.div_ceil(2), h.div_ceil(2));
        }
    }

    /// Whether it is less than that.
    fn less(&mut self, b: &mut Head2, x: usize, y: usize, than: u32) -> bool {
        let mut low = 0;
        let mut known = false;
        for (k, (w, at)) in self.levels.iter().enumerate().rev() {
            let node = &mut self.nodes[at + (y >> k) * w + (x >> k)];
            node.0 = node.0.max(low);
            while node.0 < than && !node.1 {
                if b.bit() == 1 {
                    node.1 = true;
                } else {
                    node.0 += 1;
                }
            }
            (low, known) = *node;
        }
        known && low < than
    }
}

/// The bits of the header of a packet.
struct Head2<'a> {
    b: &'a [u8],
    at: usize,
    left: u32,
    now: u8,
}

impl Head2<'_> {
    fn bit(&mut self) -> usize {
        if self.left == 0 {
            // After eight ones comes a zero that does not count.
            self.left = if self.now == 0xff { 7 } else { 8 };
            self.now = self.b.get(self.at).copied().unwrap_or(0);
            self.at += 1;
        }
        self.left -= 1;
        (self.now >> self.left) as usize & 1
    }
    fn bits(&mut self, n: usize) -> usize {
        (0..n).fold(0, |v, _| v << 1 | self.bit())
    }
}

#[derive(Default)]
struct Block {
    /// Within its band.
    x: Range<usize>,
    y: Range<usize>,
    seen: bool,
    /// How many of its highest bits are zero everywhere.
    empty: u32,
    long: usize,
    /// How many passes there are in a row, and how many there may be.
    runs: Vec<(usize, usize)>,
    /// Where they lie: from, how many, for which of the runs.
    data: Vec<(usize, usize, usize)>,
}

struct Band {
    /// Which it is: 0 is the small picture, then those with finer changes
    /// across, downwards, and in both.
    kind: usize,
    /// Its number for the steps.
    step: usize,
    w: usize,
    seen: Tree,
    empty: Tree,
    blocks: Vec<Block>,
}

struct Precinct {
    c: usize,
    r: usize,
    /// In which order they come.
    x: usize,
    y: usize,
    layer: usize,
    bands: Vec<Band>,
}

type Rect = [usize; 4];

struct Tile<'a> {
    head: Head,
    data: Cow<'a, [u8]>,
    /// Where each component lies.
    places: Vec<Rect>,
    precincts: Vec<Precinct>,
    /// Blocks of which the next strip needs something as well.
    kept: RefCell<HashMap<(usize, usize, usize), (Vec<i16>, Room)>>,
    /// What the precincts and all in them take.
    room: Room,
}

/// The size of a picture that was halved so many times.
fn halved(r: Rect, n: usize) -> Rect {
    r.map(|v| (v + (1usize << n) - 1) >> n)
}

impl<'a> Tile<'a> {
    fn open(j: &Jpx<'a>, i: usize, over: &dyn Fn() -> bool) -> Option<Tile<'a>> {
        let piece = &j.pieces[i];
        let mut room = Room::of(piece.head.as_ref()?.bytes())?;
        let head = piece.head.clone()?;
        let data = match &piece.data[..] {
            [one] => Cow::Borrowed(*one),
            many => {
                room.more(many.iter().map(|d| d.len()).sum())?;
                Cow::Owned(many.concat())
            }
        };
        let (p, q) = (i % j.wide, i / j.wide);
        let (x0, x1) = ((j.tx + p * j.tw).max(j.x0), (j.tx + (p + 1) * j.tw).min(j.x1));
        let (y0, y1) = ((j.ty + q * j.th).max(j.y0), (j.ty + (q + 1) * j.th).min(j.y1));
        let mut t = Tile { head, data, places: Vec::new(), precincts: Vec::new(), kept: RefCell::default(), room };
        let mut left = BLOCKS;
        for (c, part) in j.parts.iter().enumerate() {
            let place = [up(x0, part.dx), up(x1, part.dx), up(y0, part.dy), up(y1, part.dy)];
            t.places.push(place);
            let s = &t.head.styles[c];
            for r in 0..=s.levels {
                let up = s.levels - r;
                let own = halved(place, up);
                if own[0] >= own[1] || own[2] >= own[3] {
                    continue;
                }
                let (pw, ph) = s.precinct(r);
                // Those of the bands are half as large.
                let half = (r > 0) as u32;
                if half > pw.min(ph) {
                    return None;
                }
                let (px, py) = (own[0] >> pw..(own[1] - 1 >> pw) + 1, own[2] >> ph..(own[3] - 1 >> ph) + 1);
                // With the lists of up to three bands each.
                t.room.more(px.len().checked_mul(py.len())?.checked_mul(1 << 10)?)?;
                let (bw, bh) = (s.bw.min(pw - half), s.bh.min(ph - half));
                let at = |i: usize, first: bool, own: usize, p: u32, d: usize, from: usize| if first && own % (1 << p) != 0 { from } else { (i << p) * d << up };
                for y in py.clone() {
                    for x in px.clone() {
                        let mut bands = Vec::new();
                        for kind in if r == 0 { 0..1 } else { 1..4 } {
                            let b = band(place, up + half as usize, kind);
                            let cut = |a: usize, p: u32, lo: usize, hi: usize| ((a << (p - half)).max(lo), ((a + 1) << (p - half)).min(hi));
                            let ((bx0, bx1), (by0, by1)) = (cut(x, pw, b[0], b[1]), cut(y, ph, b[2], b[3]));
                            let mut blocks = Vec::new();
                            let mut w = 0;
                            let mut h = 0;
                            if bx0 < bx1 && by0 < by1 {
                                (w, h) = ((bx1 - 1 >> bw) - (bx0 >> bw) + 1, (by1 - 1 >> bh) - (by0 >> bh) + 1);
                                left = left.checked_sub(w.checked_mul(h)?)?;
                                t.room.more(w * h * (size_of::<Block>() + 64))?;
                                for v in by0 >> bh..(by1 - 1 >> bh) + 1 {
                                    for u in bx0 >> bw..(bx1 - 1 >> bw) + 1 {
                                        blocks.push(Block {
                                            x: (u << bw).max(bx0)..((u + 1) << bw).min(bx1),
                                            y: (v << bh).max(by0)..((v + 1) << bh).min(by1),
                                            long: 3,
                                            ..Block::default()
                                        });
                                    }
                                }
                            }
                            bands.push(Band { kind, step: kind.saturating_sub(1), w, seen: Tree::new(w, h), empty: Tree::new(w, h), blocks });
                        }
                        t.precincts.push(Precinct {
                            c,
                            r,
                            x: at(x, x == px.start, own[0], pw, part.dx, x0),
                            y: at(y, y == py.start, own[2], ph, part.dy, y0),
                            layer: 0,
                            bands,
                        });
                    }
                }
            }
        }
        t.packets(over);
        Some(t)
    }

    /// Finds what belongs to which block.
    fn packets(&mut self, over: &dyn Fn() -> bool) -> Option<()> {
        let mut orders = self.head.orders.clone();
        if orders.is_empty() {
            orders.push(Order { from: (0, 0), to: (33, usize::MAX), layers: self.head.layers, kind: self.head.order });
        }
        let mut at = 0;
        for o in orders {
            if over() {
                return None;
            }
            let all = &self.precincts;
            let mut list: Vec<usize> = (0..all.len()).filter(|i| (o.from.0..o.to.0).contains(&all[*i].r) && (o.from.1..o.to.1).contains(&all[*i].c)).collect();
            // Those that are equal stay in their order.
            list.sort_by_key(|i| {
                let p = &all[*i];
                match o.kind {
                    0 | 1 => [p.r, p.c, 0, 0],
                    2 => [p.r, p.y, p.x, p.c],
                    3 => [p.y, p.x, p.c, p.r],
                    _ => [p.c, p.y, p.x, p.r],
                }
            });
            let layers = o.layers.min(self.head.layers);
            match o.kind {
                0 => {
                    for l in 0..layers {
                        for i in &list {
                            at = self.packet(*i, l, at, over)?;
                        }
                    }
                }
                1 => {
                    for list in list.chunk_by(|a, b| self.precincts[*a].r == self.precincts[*b].r).map(|l| l.to_vec()).collect::<Vec<_>>() {
                        for l in 0..layers {
                            for i in &list {
                                at = self.packet(*i, l, at, over)?;
                            }
                        }
                    }
                }
                _ => {
                    for i in &list {
                        for l in 0..layers {
                            at = self.packet(*i, l, at, over)?;
                        }
                    }
                }
            }
        }
        Some(())
    }

    fn packet(&mut self, i: usize, layer: usize, mut at: usize, over: &dyn Fn() -> bool) -> Option<usize> {
        let p = &mut self.precincts[i];
        if over() {
            return None;
        }
        // It was there before.
        if layer < p.layer {
            return Some(at);
        }
        p.layer = layer + 1;
        let d = &self.data[..];
        if d.get(at..at + 2) == Some(&[0xff, 0x91]) {
            at += 6;
        }
        if at >= d.len() {
            return None;
        }
        let how = self.head.styles[p.c].how;
        let mut b = Head2 { b: d, at, left: 0, now: 0 };
        let mut come = Vec::new();
        if b.bit() == 1 {
            for (k, band) in p.bands.iter_mut().enumerate() {
                for (n, block) in band.blocks.iter_mut().enumerate() {
                    let (x, y) = (n % band.w, n / band.w);
                    let there = if block.seen { b.bit() == 1 } else { band.seen.less(&mut b, x, y, layer as u32 + 1) };
                    if !there {
                        continue;
                    }
                    if !block.seen {
                        block.seen = true;
                        while !band.empty.less(&mut b, x, y, block.empty + 1) {
                            block.empty += 1;
                            if block.empty > 64 {
                                return None;
                            }
                        }
                    }
                    // The more there are, the more is said about it.
                    let mut passes = 1;
                    for (n, last) in [(1, 1), (1, 1), (2, 3), (5, 31), (7, 128)] {
                        let v = b.bits(n);
                        passes += v;
                        if v < last {
                            break;
                        }
                    }
                    while b.bit() == 1 {
                        block.long += 1;
                        if block.long > 32 {
                            return None;
                        }
                    }
                    while passes > 0 {
                        self.room.more(64)?;
                        if block.runs.last().is_none_or(|r| r.0 == r.1) {
                            // How many may come before it begins anew.
                            let most = match (how & 4 != 0, how & 1 != 0) {
                                (true, _) => 1,
                                (_, false) => usize::MAX,
                                _ => match block.runs.last() {
                                    None => 10,
                                    Some((_, 1 | 10)) => 2,
                                    _ => 1,
                                },
                            };
                            block.runs.push((0, most));
                        }
                        let i = block.runs.len() - 1;
                        let run = &mut block.runs[i];
                        let n = passes.min(run.1 - run.0);
                        run.0 += n;
                        passes -= n;
                        let long = b.bits(block.long + n.ilog2() as usize);
                        come.push((k, x + y * band.w, long, i));
                    }
                }
            }
        }
        // A last byte of ones is followed by another one.
        if b.now == 0xff && b.left == 0 {
            b.at += 1;
        }
        // What it says may go on after the end.
        at = b.at.min(d.len());
        if d.get(at..at + 2) == Some(&[0xff, 0x92]) {
            at += 2;
        }
        for (k, n, long, i) in come {
            let end = at.checked_add(long)?.min(d.len()).max(at);
            p.bands[k].blocks[n].data.push((at, end - at, i));
            at = end;
        }
        Some(at)
    }

    /// Fills in what lies in there.
    fn draw(&self, j: &Jpx, want: Rect, out: &mut [i32], over: &dyn Fn() -> bool) -> Option<()> {
        let count = j.parts.len();
        let mut made = Vec::new();
        for (c, part) in j.parts.iter().enumerate() {
            let own = halved(self.places[c], j.less);
            let cut = [(want[0] / part.dx).max(own[0]), up(want[1], part.dx).min(own[1]), (want[2] / part.dy).max(own[2]), up(want[3], part.dy).min(own[3])];
            made.push(if cut[0] >= cut[1] || cut[2] >= cut[3] { None } else { Some((cut, self.waves(j, c, cut, over)?)) });
        }
        if self.head.mix
            && let [Some((a, (x, _))), Some((b, (y, _))), Some((c, (z, _))), ..] = &mut made[..]
            && a == b
            && b == c
        {
            match (x, y, z) {
                (Plane::Whole(x), Plane::Whole(y), Plane::Whole(z)) => {
                    for ((x, y), z) in x.iter_mut().zip(y).zip(z) {
                        let g = *x - ((*y + *z) >> 2);
                        (*x, *y, *z) = (*z + g, g, *y + g);
                    }
                }
                (Plane::Real(x), Plane::Real(y), Plane::Real(z)) => {
                    for ((x, y), z) in x.iter_mut().zip(y).zip(z) {
                        let (l, b, r) = (*x, *y, *z);
                        (*x, *y, *z) = (l + 1.402 * r, l - 0.344136 * b - 0.714136 * r, l + 1.772 * b);
                    }
                }
                _ => {}
            }
        }
        let wide = want[1] - want[0];
        for (c, (part, made)) in j.parts.iter().zip(&made).enumerate() {
            let Some((cut, (plane, _))) = made else {
                continue;
            };
            let most = (1i32 << part.bits) - 1;
            let shift = if part.signed { 0 } else { 1 << (part.bits - 1) };
            let w = cut[1] - cut[0];
            // Fewer numbers than pixels stand for several of them.
            let (x0, x1) = ((cut[0] * part.dx).max(want[0]), (cut[1] * part.dx).min(want[1]));
            for y in (cut[2] * part.dy).max(want[2])..(cut[3] * part.dy).min(want[3]) {
                let to = &mut out[(y - want[2]) * wide * count..][..wide * count];
                let from = (y / part.dy - cut[2]) * w;
                let to = to[(x0 - want[0]) * count..].iter_mut().skip(c).step_by(count);
                let at = |x: usize| from + if part.dx == 1 { x - cut[0] } else { x / part.dx - cut[0] };
                match plane {
                    Plane::Whole(p) => to.zip(x0..x1).for_each(|(o, x)| *o = (p[at(x)] + shift).clamp(0, most)),
                    Plane::Real(p) => to.zip(x0..x1).for_each(|(o, x)| *o = ((p[at(x)] + 0.5).floor() as i32 + shift).clamp(0, most)),
                }
            }
        }
        Some(())
    }

    fn waves(&self, j: &Jpx, c: usize, cut: Rect, over: &dyn Fn() -> bool) -> Option<(Plane, Room)> {
        let s = &self.head.styles[c];
        if s.levels < j.less {
            return None;
        }
        Some(if s.whole {
            let (v, room) = self.made::<i32>(j, c, cut, over)?;
            (Plane::Whole(v), room)
        } else {
            let (v, room) = self.made::<f32>(j, c, cut, over)?;
            (Plane::Real(v), room)
        })
    }

    /// From the smallest to the size that is needed, always only the part
    /// that counts for it.
    fn made<T: Wave>(&self, j: &Jpx, c: usize, cut: Rect, over: &dyn Fn() -> bool) -> Option<(Vec<T>, Room)> {
        let s = &self.head.styles[c];
        let top = s.levels - j.less;
        let own = |r: usize| halved(self.places[c], s.levels - r);
        let mut parts = vec![[0; 4]; top + 1];
        let mut need = cut;
        for r in (0..=top).rev() {
            let o = own(r);
            // A few more, as each depends on those next to it.
            let more = if r == 0 { 0 } else { 4 };
            need = [need[0].saturating_sub(more).max(o[0]), (need[1] + more).min(o[1]), need[2].saturating_sub(more).max(o[2]), (need[3] + more).min(o[3])];
            parts[r] = need;
            need = [need[0] / 2, need[1].div_ceil(2), need[2] / 2, need[3].div_ceil(2)];
        }
        let (mut last, mut room): (Vec<T>, Room) = Default::default();
        let mut decode = Decode::default();
        for r in 0..=top {
            let [x0, x1, y0, y1] = parts[r];
            let w = x1 - x0;
            let own_room = Room::list::<T>(w * (y1 - y0))?;
            let mut now = vec![T::default(); w * (y1 - y0)];
            if r > 0 {
                // What there is goes to the even places.
                let p = parts[r - 1];
                let pw = p[1] - p[0];
                for y in (y0.next_multiple_of(2)..y1).step_by(2) {
                    let from = &last[(y / 2 - p[2]) * pw..][..pw];
                    let x = x0.next_multiple_of(2);
                    now[(y - y0) * w..][..w].iter_mut().skip(x - x0).step_by(2).zip(&from[x / 2 - p[0]..]).for_each(|(n, l)| *n = *l);
                }
            }
            for (pi, p) in self.precincts.iter().enumerate().filter(|(_, p)| p.c == c && p.r == r) {
                for b in &p.bands {
                    let steps = &self.head.steps[c];
                    let Some((e, m)) = steps.of(r, b.step) else {
                        continue;
                    };
                    let lifted = self.head.lifted[c];
                    let planes = (steps.guard + e + lifted).saturating_sub(1);
                    let gain = [0, 1, 1, 2][b.kind];
                    // Half of it, as they come with one more bit.
                    let step = 2f32.powi((j.parts[c].bits + gain) as i32 - e as i32) * (1.0 + m as f32 / 2048.0) / 2.0;
                    let (ox, oy, k) = if r == 0 { (0, 0, 1) } else { (b.kind & 1, b.kind >> 1, 2) };
                    for (bi, block) in b.blocks.iter().enumerate().filter(|(_, b)| !b.data.is_empty()) {
                        let (bx, by) = (block.x.start * k + ox, block.y.start * k + oy);
                        if bx >= x1 || by >= y1 || (block.x.end - 1) * k + ox < x0 || (block.y.end - 1) * k + oy < y0 {
                            continue;
                        }
                        if over() {
                            return None;
                        }
                        let known = self.kept.borrow_mut().remove(&(pi, b.kind, bi));
                        if let Some((v, _)) = &known {
                            decode.values.clear();
                            decode.values.extend(v.iter().map(|v| *v as i32));
                        } else if !decode.block(block, &self.data, b.kind, s.how, planes) {
                            continue;
                        }
                        if y1 < own(r)[3] && block.y.end * k + 8 > y1 {
                            let v = known.or_else(|| {
                                let room = Room::list::<i16>(decode.values.len())?;
                                Some((decode.values.iter().map(|v| i16::try_from(*v).ok()).collect::<Option<_>>()?, room))
                            });
                            self.kept.borrow_mut().extend(v.map(|v| ((pi, b.kind, bi), v)));
                        }
                        let bw = block.x.len();
                        for (i, y) in block.y.clone().enumerate() {
                            let y = y * k + oy;
                            if !(y0..y1).contains(&y) {
                                continue;
                            }
                            let row = &mut now[(y - y0) * w..][..w];
                            let skip = if bx < x0 { (x0 - bx).div_ceil(k) } else { 0 };
                            let from = &decode.values[i * bw..][..bw][skip..];
                            for (o, v) in row[bx + skip * k - x0..].iter_mut().step_by(k).zip(from) {
                                let v = if lifted > 0 && v.unsigned_abs() >> 1 >= 1 << lifted.min(30) { v >> lifted } else { *v };
                                *o = T::from(v, step);
                            }
                        }
                    }
                }
            }
            if r > 0 {
                let o = own(r);
                across(&mut now, w, x0 % 2, o[1] - o[0] == 1);
                down(&mut now, w, y0 % 2, o[3] - o[2] == 1);
            }
            (last, room) = (now, own_room);
        }
        // Without what was only needed for others.
        let p = parts[top];
        if p != cut {
            let (w, pw) = (cut[1] - cut[0], p[1] - p[0]);
            let mut to = 0;
            for y in cut[2]..cut[3] {
                let from = (y - p[2]) * pw + cut[0] - p[0];
                last.copy_within(from..from + w, to);
                to += w;
            }
            last.truncate(to);
        }
        Some((last, room))
    }
}

enum Plane {
    Whole(Vec<i32>),
    Real(Vec<f32>),
}

/// Where a band lies that was halved so many times.
fn band(place: Rect, n: usize, kind: usize) -> Rect {
    if kind == 0 {
        return halved(place, n);
    }
    let one = |v: usize, odd: usize| (v + (1usize << n) - 1).saturating_sub(odd << (n - 1)) >> n;
    let (x, y) = (kind & 1, kind >> 1);
    [one(place[0], x), one(place[1], x), one(place[2], y), one(place[3], y)]
}

/// One of the two kinds of waves.
trait Wave: Copy + Default {
    /// How often each second number is changed by those next to it, beginning
    /// with the even ones.
    const STEPS: usize;
    fn from(v: i32, step: f32) -> Self;
    fn first(self, odd: bool) -> Self;
    fn step(self, i: usize, a: Self, b: Self) -> Self;
    fn half(self) -> Self;
}

impl Wave for i32 {
    const STEPS: usize = 2;
    fn from(v: i32, _: f32) -> i32 {
        if v < 0 { -(-v >> 1) } else { v >> 1 }
    }
    #[inline(always)]
    fn first(self, _: bool) -> i32 {
        self
    }
    #[inline(always)]
    fn step(self, i: usize, a: i32, b: i32) -> i32 {
        if i == 0 { self.wrapping_sub(a.wrapping_add(b).wrapping_add(2) >> 2) } else { self.wrapping_add(a.wrapping_add(b) >> 1) }
    }
    fn half(self) -> i32 {
        self >> 1
    }
}

impl Wave for f32 {
    const STEPS: usize = 4;
    fn from(v: i32, step: f32) -> f32 {
        v as f32 * step
    }
    #[inline(always)]
    fn first(self, odd: bool) -> f32 {
        const K: f32 = 1.230_174_1;
        self * if odd { 1.0 / K } else { K }
    }
    #[inline(always)]
    fn step(self, i: usize, a: f32, b: f32) -> f32 {
        self - [0.443_506_85, 0.882_911_1, -0.052_980_12, -1.586_134_3][i] * (a + b)
    }
    fn half(self) -> f32 {
        self / 2.0
    }
}

/// Puts the waves of each row together. `odd` tells whether it begins with an
/// odd place.
fn across<T: Wave>(all: &mut [T], w: usize, odd: usize, alone: bool) {
    if w == 0 {
        return;
    }
    if w == 1 {
        if alone && odd == 1 {
            all.iter_mut().for_each(|v| *v = v.half());
        }
        return;
    }
    for row in all.chunks_exact_mut(w) {
        row.iter_mut().skip(odd).step_by(2).for_each(|v| *v = v.first(false));
        row.iter_mut().skip(1 - odd).step_by(2).for_each(|v| *v = v.first(true));
        for i in 0..T::STEPS {
            let from = (i + odd) % 2;
            if from == 0 {
                row[0] = row[0].step(i, row[1], row[1]);
            }
            let mut x = if from == 0 { 2 } else { 1 };
            while x + 1 < w {
                row[x] = row[x].step(i, row[x - 1], row[x + 1]);
                x += 2;
            }
            if x < w {
                row[x] = row[x].step(i, row[x - 1], row[x - 1]);
            }
        }
    }
}

fn down<T: Wave>(all: &mut [T], w: usize, odd: usize, alone: bool) {
    if w == 0 {
        return;
    }
    let h = all.len() / w;
    if h <= 1 {
        if alone && odd == 1 {
            all.iter_mut().for_each(|v| *v = v.half());
        }
        return;
    }
    for (y, row) in all.chunks_exact_mut(w).enumerate() {
        let odd = (y + odd) % 2 == 1;
        row.iter_mut().for_each(|v| *v = v.first(odd));
    }
    // The steps follow each other closely, so that rows are still at hand.
    for y in 0..h + T::STEPS {
        for i in 0..T::STEPS {
            let Some(y) = y.checked_sub(i).filter(|y| *y < h && (*y + odd + i) % 2 == 0) else {
                continue;
            };
            let (before, rest) = all.split_at_mut(y * w);
            let (row, after) = rest.split_at_mut(w);
            let a = if y > 0 { &before[(y - 1) * w..] } else { &after[..w] };
            let b = if y + 1 < h { &after[..w] } else { &before[(y - 1) * w..] };
            for ((v, a), b) in row.iter_mut().zip(a).zip(b) {
                *v = v.step(i, *a, *b);
            }
        }
    }
}

// What is known around a number: which of its neighbours count already, and
// which of those are less than zero.
const N: u16 = 1;
const S: u16 = 2;
const W: u16 = 4;
const E: u16 = 8;
const NW: u16 = 16;
const NE: u16 = 32;
const SW: u16 = 64;
const SE: u16 = 128;
const BELOW: u16 = 8;
const COUNTS: u16 = 1 << 12;
const AGAIN: u16 = 1 << 13;
const DONE: u16 = 1 << 14;
const NEGATIVE: u16 = 1 << 15;
const NEAR: u16 = 0xff;

/// What to expect, from the neighbours that count, for each kind of band.
static EXPECT: [[u8; 256]; 3] = {
    let mut t = [[0; 256]; 3];
    let mut i = 0;
    while i < 256 {
        let f = i as u16;
        let h = (f & W != 0) as u8 + (f & E != 0) as u8;
        let v = (f & N != 0) as u8 + (f & S != 0) as u8;
        let d = (f & NW != 0) as u8 + (f & NE != 0) as u8 + (f & SW != 0) as u8 + (f & SE != 0) as u8;
        t[0][i] = straight(h, v, d);
        t[1][i] = straight(v, h, d);
        t[2][i] = match (d, h + v) {
            (3.., _) => 8,
            (2, 1..) => 7,
            (2, _) => 6,
            (1, 2..) => 5,
            (1, 1) => 4,
            (1, _) => 3,
            (_, 2..) => 2,
            (_, n) => n,
        };
        i += 1;
    }
    t
};

const fn straight(h: u8, v: u8, d: u8) -> u8 {
    match (h, v, d) {
        (2, _, _) => 8,
        (1, 1.., _) => 7,
        (1, _, 1..) => 6,
        (1, _, _) => 5,
        (_, 2, _) => 4,
        (_, 1, _) => 3,
        (_, _, 2..) => 2,
        (_, _, d) => d,
    }
}

/// Bits as they are, but for one after eight ones.
struct Plain<'a> {
    b: &'a [u8],
    at: usize,
    left: u32,
    now: u8,
}

enum Bits<'a> {
    Guess(Mq<'a>),
    Plain(Plain<'a>),
}

#[derive(Default)]
struct Decode {
    /// With a border around them.
    flags: Vec<u16>,
    /// With one more bit, that tells the middle of what it can be.
    values: Vec<i32>,
    data: Vec<u8>,
}

impl Decode {
    fn block(&mut self, b: &Block, data: &[u8], kind: usize, how: u8, planes: u32) -> bool {
        let (w, h) = (b.x.len(), b.y.len());
        self.flags.clear();
        self.flags.resize((w + 2) * (h + 2), 0);
        self.values.clear();
        self.values.resize(w * h, 0);
        let Some(mut plane) = planes.checked_sub(1 + b.empty).filter(|p| *p < 29) else {
            return false;
        };
        self.data.clear();
        // No more than these can count.
        let runs = &b.runs[..b.runs.len().min(100)];
        let mut ends = vec![0; runs.len() + 1];
        for i in 0..runs.len() {
            for (from, n, _) in b.data.iter().filter(|d| d.2 == i) {
                self.data.extend_from_slice(&data[*from..from + n]);
            }
            ends[i + 1] = self.data.len();
        }
        let fresh = || {
            let mut l = [0u8; 19];
            (l[0], l[17], l[18]) = (4 << 1, 3 << 1, 46 << 1);
            l
        };
        let mut learnt = fresh();
        // The first plane has only the last of the three passes.
        let mut pass = 2;
        let mut count = 0;
        let all = std::mem::take(&mut self.data);
        'all: for (i, run) in runs.iter().enumerate() {
            let d = &all[ends[i]..ends[i + 1]];
            let raw = how & 1 != 0 && count >= 10 && pass < 2;
            let mut bits = if raw { Bits::Plain(Plain { b: d, at: 0, left: 0, now: 0 }) } else { Bits::Guess(Mq::new(d)) };
            for _ in 0..run.0 {
                let mut p = Pass {
                    flags: &mut self.flags,
                    values: &mut self.values,
                    learnt: &mut learnt,
                    w,
                    h,
                    plane,
                    expect: &EXPECT[[0, 1, 0, 2][kind]],
                    causal: how & 8 != 0,
                };
                match (&mut bits, pass) {
                    (Bits::Guess(m), 0) => p.new_ones(|l, i| m.bit(&mut l[i]) == 1, false),
                    (Bits::Plain(b), 0) => p.new_ones(|_, _| b.bit(), true),
                    (Bits::Guess(m), 1) => p.finer(|l, i| m.bit(&mut l[i]) == 1),
                    (Bits::Plain(b), 1) => p.finer(|_, _| b.bit()),
                    (Bits::Guess(m), _) => {
                        p.rest(m);
                        if how & 32 != 0 {
                            (0..4).for_each(|_| _ = m.bit(&mut learnt[18]));
                        }
                    }
                    _ => break 'all,
                }
                if how & 2 != 0 {
                    learnt = fresh();
                }
                count += 1;
                pass += 1;
                if pass == 3 {
                    pass = 0;
                    if plane == 0 {
                        break 'all;
                    }
                    plane -= 1;
                }
            }
        }
        self.data = all;
        for (y, row) in self.values.chunks_exact_mut(w).enumerate() {
            for (v, f) in row.iter_mut().zip(&self.flags[(y + 1) * (w + 2) + 1..]) {
                if f & NEGATIVE != 0 {
                    *v = -*v;
                }
            }
        }
        true
    }
}

impl Plain<'_> {
    fn bit(&mut self) -> bool {
        if self.left == 0 {
            self.left = if self.now == 0xff { 7 } else { 8 };
            self.now = self.b.get(self.at).copied().unwrap_or(0xff);
            self.at += 1;
        }
        self.left -= 1;
        self.now >> self.left & 1 == 1
    }
}

type Learnt = [Seen; 19];

/// One time through all numbers of a block, four rows at once.
struct Pass<'t> {
    flags: &'t mut [u16],
    values: &'t mut [i32],
    learnt: &'t mut Learnt,
    w: usize,
    h: usize,
    plane: u32,
    expect: &'static [u8; 256],
    /// Nothing counts from the four rows below.
    causal: bool,
}

impl Pass<'_> {
    /// From now on it counts.
    #[inline]
    fn begin(&mut self, x: usize, y: usize, i: usize, negative: bool) {
        let f = self.w + 2;
        self.values[y * self.w + x] = 3 << self.plane;
        self.flags[i] |= COUNTS | if negative { NEGATIVE } else { 0 };
        let sign = |b: u16| if negative { b | b << BELOW } else { b };
        if !(self.causal && y % 4 == 0) {
            self.flags[i - f] |= sign(S);
            self.flags[i - f - 1] |= SE;
            self.flags[i - f + 1] |= SW;
        }
        self.flags[i - 1] |= sign(E);
        self.flags[i + 1] |= sign(W);
        self.flags[i + f] |= sign(N);
        self.flags[i + f - 1] |= NE;
        self.flags[i + f + 1] |= NW;
    }

    /// Which way is more likely, from those next to it, and whether to turn
    /// the answer.
    fn sign(f: u16) -> (usize, bool) {
        let one = |b: u16| {
            if f & b == 0 {
                0
            } else if f & b << BELOW == 0 {
                1
            } else {
                -1
            }
        };
        let (h, v) = ((one(W) + one(E)).clamp(-1, 1), (one(N) + one(S)).clamp(-1, 1));
        let turn = h < 0 || h == 0 && v < 0;
        let (h, v) = if turn { (-h, -v) } else { (h, v) };
        (if h == 0 { 9 + v as usize } else { (12 + v) as usize }, turn)
    }

    fn new_ones(&mut self, mut bit: impl FnMut(&mut Learnt, usize) -> bool, plain: bool) {
        for top in (0..self.h).step_by(4) {
            for x in 0..self.w {
                for y in top..(top + 4).min(self.h) {
                    let i = (y + 1) * (self.w + 2) + x + 1;
                    let f = self.flags[i];
                    if f & COUNTS != 0 || f & NEAR == 0 {
                        continue;
                    }
                    if bit(self.learnt, self.expect[(f & NEAR) as usize] as usize) {
                        let (c, turn) = Self::sign(f);
                        let s = bit(self.learnt, c) != (turn && !plain);
                        self.begin(x, y, i, s);
                    }
                    self.flags[i] |= DONE;
                }
            }
        }
    }

    fn finer(&mut self, mut bit: impl FnMut(&mut Learnt, usize) -> bool) {
        for top in (0..self.h).step_by(4) {
            for x in 0..self.w {
                for y in top..(top + 4).min(self.h) {
                    let i = (y + 1) * (self.w + 2) + x + 1;
                    let f = self.flags[i];
                    if f & (COUNTS | DONE) != COUNTS {
                        continue;
                    }
                    let c = if f & AGAIN != 0 { 16 } else { 14 + (f & NEAR != 0) as usize };
                    let more = 1 << self.plane;
                    self.values[y * self.w + x] += if bit(self.learnt, c) { more } else { -more };
                    self.flags[i] |= AGAIN;
                }
            }
        }
    }

    fn rest(&mut self, m: &mut Mq) {
        let wide = self.w + 2;
        for top in (0..self.h).step_by(4) {
            for x in 0..self.w {
                let mut y = top;
                let first = (top + 1) * wide + x + 1;
                let mut found = false;
                if top + 4 <= self.h && (0..4).all(|k| self.flags[first + k * wide] & (COUNTS | DONE | NEAR) == 0) {
                    // Most often there is nothing in all four.
                    if m.bit(&mut self.learnt[17]) == 0 {
                        continue;
                    }
                    y += (m.bit(&mut self.learnt[18]) << 1 | m.bit(&mut self.learnt[18])) as usize;
                    found = true;
                }
                while y < (top + 4).min(self.h) {
                    let i = (y + 1) * wide + x + 1;
                    let f = self.flags[i];
                    if f & (COUNTS | DONE) == 0 && (found || m.bit(&mut self.learnt[self.expect[(f & NEAR) as usize] as usize]) == 1) {
                        let (c, turn) = Self::sign(f);
                        let s = (m.bit(&mut self.learnt[c]) == 1) != turn;
                        self.begin(x, y, i, s);
                    }
                    found = false;
                    y += 1;
                }
            }
        }
        self.flags.iter_mut().for_each(|f| *f &= !DONE);
    }
}

#[cfg(test)]
#[test]
fn what_is_cut_off_does_no_harm() {
    let mut b = vec![0xff, 0x4f, 0xff, 0x51, 0, 41, 0, 0];
    for n in [16u32, 16, 0, 0, 16, 16, 0, 0] {
        b.extend(n.to_be_bytes());
    }
    b.extend([0, 1, 7, 1, 1]);
    // Two layers, halved once, in blocks of 8 by 8.
    b.extend([0xff, 0x52, 0, 12, 0, 0, 0, 2, 0, 1, 1, 1, 0, 1]);
    b.extend([0xff, 0x5c, 0, 7, 0x40, 64, 72, 72, 80]);
    b.extend([0xff, 0x90, 0, 10, 0, 0, 0, 0, 0, 0, 0, 1, 0xff, 0x93]);
    let ask = Ask { w: 16, h: 16, part: None };
    let mut rows = 0;
    for first in 0..=255 {
        for more in [&[][..], &[0], &[0x7f], &[0xff], &[0x91], &[0xff, 0xff], &[0xa5, 0x3c, 0xff, 0x91], &[0xff; 40]] {
            let all = [&b[..], &[first], more].concat();
            let mut j = Jpx::open(&all).unwrap();
            j.fit(&ask);
            j.read(&ask, &|| false, &mut |_, _| rows += 1);
        }
    }
    assert_eq!(rows, 256 * 8 * 16);
}
