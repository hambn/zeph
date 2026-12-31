//! H.264, as the standard says it (ITU-T H.264, 08/2021): pictures whole, 8 bits, with a quarter of the colours or none.
//! That is what phones, cameras, screen recorders and the web make. Films in half pictures are not read.

mod bits;
mod cabac;
mod deblock;
mod head;
mod inter;
mod intra;
mod macroblock;
mod motion;
mod params;
mod pic;
mod syntax;
mod tables;
mod transform;

use std::collections::VecDeque;
use std::rc::Rc;

use bits::Bits;
use deblock::Edges;
use head::{Head, Kind, Mark};
use macroblock::{Mb, Mixing, Ref, Slice, Source};
use motion::{Direct, Moves, between};
use params::{Order, Pps, Scales, Sps};
pub use pic::Pic;

/// A picture later ones are made from.
struct Kept {
    pic: Rc<Pic>,
    num: i32,
    long: Option<u32>,
}

/// What is known of the picture being read.
struct Now {
    pic: Pic,
    pts: f64,
    s: Rc<Sps>,
    kept: bool,
    idr: bool,
    long: bool,
    marks: Option<Vec<Mark>>,
    num: i32,
    slices: Vec<Edges>,
}

/// How a picture is to be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// In pixels, with what is cut off at the left, right, top and bottom.
    pub size: (usize, usize),
    pub crop: [usize; 4],
    pub aspect: (u32, u32),
    pub mono: bool,
    pub full: bool,
    pub matrix: u8,
}

/// A picture that is ready, but may have to wait for one that is seen before it.
struct Ready {
    pic: Rc<Pic>,
    pts: f64,
}

#[derive(Default)]
pub struct Avc {
    /// How many bytes the length of a unit has.
    length: usize,
    sps: Vec<Rc<Sps>>,
    pps: Vec<Rc<Pps>>,
    /// The settings in use, and what is made of them.
    active: Option<(Rc<Sps>, Rc<Pps>, Rc<Scales>)>,
    kept: Vec<Kept>,
    mbs: Vec<Mb>,
    now: Option<Now>,
    /// Pictures nobody looks at any more, to be used again.
    spare: Vec<Rc<Pic>>,
    waiting: Vec<Ready>,
    out: VecDeque<Ready>,
    ids: u32,
    /// The number and the order of the last picture that was kept, and of the last one at all.
    last_kept: (i32, i32),
    last_num: i32,
    turns: i32,
    last_low: i32,
    most_long: u32,
    plain: Vec<u8>,
}

impl Avc {
    /// From what the file says before the first picture.
    pub fn new(config: &[u8]) -> Option<Avc> {
        let mut d = Avc { length: (config.get(4)? & 3) as usize + 1, ..Avc::default() };
        let mut at = 5;
        for mask in [31, 255] {
            let n = config.get(at)? & mask;
            at += 1;
            for _ in 0..n {
                let len = u16::from_be_bytes([*config.get(at)?, *config.get(at + 1)?]) as usize;
                d.settings(config.get(at + 2..at + 2 + len)?);
                at += 2 + len;
            }
        }
        (!d.sps.is_empty() && !d.pps.is_empty()).then_some(d)
    }

    pub fn look(&self) -> Option<Look> {
        let s = self.active.as_ref().map(|a| &a.0).or(self.sps.first())?;
        Some(Look { size: (s.w * 16, s.h * 16), crop: s.crop, aspect: s.aspect, mono: s.mono, full: s.full, matrix: s.matrix })
    }

    /// Whether the pictures in `data` are of a kind that is read here. Only looks at how they begin.
    pub fn knows(&mut self, data: &[u8]) -> bool {
        units(data, self.length).all(|unit| match unit.first().map_or(0, |u| u & 31) {
            1 | 5 => {
                let mut start = Vec::new();
                bits::plain(&unit[..unit.len().min(1 << 10)], &mut start);
                let mut b = Bits::new(&start[1..]);
                let wants = head::wants(&b);
                let p = self.pps.iter().find(|p| p.id == wants);
                let s = p.and_then(|p| self.sps.iter().find(|s| s.id == p.sps));
                p.zip(s).is_some_and(|(p, s)| Head::read(&mut b, unit[0], s, p).is_some())
            }
            7 | 8 => self.settings(unit),
            2..=4 => false,
            _ => true,
        })
    }

    /// False when they ask for something that isn't read here.
    fn settings(&mut self, unit: &[u8]) -> bool {
        let mut own = std::mem::take(&mut self.plain);
        bits::plain(unit, &mut own);
        let mut b = Bits::new(own.get(1..).unwrap_or(&[]));
        let known = match unit.first().map_or(0, |u| u & 31) {
            7 => {
                let s = Sps::read(&mut b);
                let known = s.is_some();
                if let Some(s) = s
                    && !self.sps.iter().any(|o| **o == s)
                {
                    self.sps.retain(|o| o.id != s.id);
                    self.sps.push(Rc::new(s));
                }
                known
            }
            8 => {
                let p = Pps::read(&mut b);
                let known = p.is_some();
                if let Some(p) = p
                    && !self.pps.iter().any(|o| **o == p)
                {
                    self.pps.retain(|o| o.id != p.id);
                    self.pps.push(Rc::new(p));
                }
                known
            }
            _ => true,
        };
        self.plain = own;
        known
    }

    /// Reads the units of one picture. With `hurry`, one that no other needs is left out.
    pub fn feed(&mut self, data: &[u8], pts: f64, hurry: bool) {
        for unit in units(data, self.length) {
            match unit.first().map_or(0, |u| u & 31) {
                1 | 5 => {
                    if hurry && unit[0] >> 5 & 3 == 0 {
                        continue;
                    }
                    let mut own = std::mem::take(&mut self.plain);
                    bits::plain(unit, &mut own);
                    self.slice(&own, pts);
                    self.plain = own;
                }
                7 | 8 => {
                    self.finish();
                    self.settings(unit);
                }
                _ => {}
            }
        }
        self.finish();
    }

    /// The next picture in the order they are seen, and when.
    pub fn next(&mut self) -> Option<(Rc<Pic>, f64)> {
        let r = self.out.pop_front()?;
        self.spare.push(r.pic.clone());
        Some((r.pic, r.pts))
    }

    /// Lets those out that wait for more.
    pub fn end(&mut self) {
        self.finish();
        self.release(0);
    }

    /// Forgets all pictures, to go on somewhere else.
    pub fn clear(&mut self) {
        self.now = None;
        self.forget();
        for r in std::mem::take(&mut self.waiting).into_iter().chain(std::mem::take(&mut self.out)) {
            self.spare.push(r.pic);
        }
    }

    fn forget(&mut self) {
        self.spare.extend(std::mem::take(&mut self.kept).into_iter().map(|k| k.pic));
        self.most_long = 0;
    }

    /// Lets the first of the waiting go until there are `n`.
    fn release(&mut self, n: usize) {
        while self.waiting.len() > n {
            let first = (0..self.waiting.len()).min_by_key(|&i| self.waiting[i].pic.poc);
            let Some(first) = first else { return };
            self.out.push_back(self.waiting.remove(first));
        }
    }

    fn slice(&mut self, unit: &[u8], pts: f64) -> Option<()> {
        let mut b = Bits::new(unit.get(1..)?);
        let wants = head::wants(&b);
        let p = self.pps.iter().find(|p| p.id == wants)?.clone();
        let s = self.sps.iter().find(|s| s.id == p.sps)?.clone();
        let h = Head::read(&mut b, unit[0], &s, &p)?;
        if h.redundant {
            return None;
        }
        if self.now.is_some() && self.mbs.get(h.first).is_none_or(|m| m.slice != 0) {
            self.finish();
        }
        if !self.active.as_ref().is_some_and(|(os, op, _)| Rc::ptr_eq(os, &s) && Rc::ptr_eq(op, &p)) {
            if !self.active.as_ref().is_some_and(|(os, ..)| Rc::ptr_eq(os, &s)) {
                self.finish();
                self.change(&s);
            }
            self.active = Some((s.clone(), p.clone(), Rc::new(Scales::new(&s, &p))));
        }
        let scales = self.active.as_ref()?.2.clone();
        if self.now.is_none() {
            self.start(&h, &s, &p, pts);
        }
        let lists = self.lists(&h, &s)?;
        let now = self.now.as_mut()?;
        if now.slices.len() >= u16::MAX as usize {
            return None;
        }
        now.slices.push(Edges { filter: h.filter, alpha: h.alpha, beta: h.beta });
        let poc = now.pic.poc;
        let mut direct = Direct::default();
        let mut mixing = Mixing::Even;
        if h.kind == Kind::B {
            direct.parts = lists[0].iter().map(|a| between(poc, a, &lists[1][0])).collect();
            if p.bipred == 2 {
                let part = |a: &Ref, b: &Ref| match between(poc, a, b) {
                    Some(v) if !b.long && (-64..=128).contains(&(v >> 2)) => v >> 2,
                    _ => 32,
                };
                mixing = Mixing::Time(lists[0].iter().map(|a| std::array::from_fn(|i| lists[1].get(i).map_or(32, |b| part(a, b)))).collect());
            }
        }
        if let Some(w) = &h.weights {
            mixing = Mixing::Said(w.clone());
        }
        let from = if p.cabac {
            b.align();
            Source::Packed(Box::new(cabac::Cabac::new(&unit[1..], b.at() / 8, h.start, h.qp)))
        } else {
            Source::Bits(b)
        };
        Slice {
            s: &s,
            p: &p,
            h: &h,
            scales: &scales,
            from,
            number: now.slices.len() as u16,
            pic: &mut now.pic,
            mbs: &mut self.mbs,
            lists: &lists,
            mixing,
            direct,
            qp: h.qp,
            turned: false,
            at: 0,
            x: 0,
            y: 0,
            mb: Mb::default(),
            a: None,
            b: None,
            c: None,
            d: None,
            moves: Box::new(Moves::NEW),
            coef: Box::new([0; 384]),
        }
        .run()
    }

    /// Other settings: all pictures before are done.
    fn change(&mut self, s: &Sps) {
        self.release(0);
        self.forget();
        self.spare.clear();
        self.mbs = vec![Mb::default(); s.w * s.h];
    }

    fn fresh(&mut self, s: &Sps) -> Pic {
        let free = self.spare.iter().position(|p| Rc::strong_count(p) == 1);
        let old = free.and_then(|i| Rc::try_unwrap(self.spare.swap_remove(i)).ok());
        // Others are still in use, and will be let go of there.
        self.spare.retain(|p| Rc::strong_count(p) == 1);
        self.spare.truncate(2);
        self.ids = self.ids % (u32::MAX - 1) + 1;
        let mut p = old.filter(|p| (p.w, p.h) == (s.w, s.h)).unwrap_or_else(|| Pic::new(s.w, s.h));
        p.id = self.ids;
        p
    }

    fn start(&mut self, h: &Head, s: &Rc<Sps>, p: &Pps, pts: f64) {
        let full = 1 << s.num_bits;
        if h.idr {
            self.last_num = 0;
            self.turns = 0;
        } else if h.num != self.last_num && h.num != (self.last_num + 1) % full && !self.kept.is_empty() {
            self.gap(h, s, full);
        }
        let mut pic = self.fresh(s);
        pic.poc = self.order(h, s, p, full);
        self.mbs.fill(Mb::default());
        self.now = Some(Now { pic, pts, s: s.clone(), kept: h.kept, idr: h.idr, long: h.long, marks: h.marks.clone(), num: h.num, slices: Vec::new() });
    }

    /// Pictures that were left out or lost. The last one takes their place.
    fn gap(&mut self, h: &Head, s: &Sps, full: i32) {
        let missing = (h.num - self.last_num - 1).rem_euclid(full);
        // More than are kept would push each other out.
        let n = missing.min(s.refs.max(1) as i32);
        let last = self.kept.iter().filter(|k| k.long.is_none()).max_by_key(|k| age(k.num, self.last_num, full));
        let Some(pic) = last.map(|k| k.pic.clone()) else { return };
        for i in (0..n).rev() {
            let num = (h.num - 1 - i).rem_euclid(full);
            self.slide(s, num, full);
            self.kept.push(Kept { pic: pic.clone(), num, long: None });
        }
    }

    /// When the picture is seen, among the others.
    fn order(&mut self, h: &Head, s: &Sps, p: &Pps, full: i32) -> i32 {
        if let Order::Low { bits } = s.order {
            let whole = 1 << bits;
            let (high, low) = if h.idr { (0, 0) } else { self.last_kept };
            let high = if h.low < low && low - h.low >= whole / 2 {
                high.wrapping_add(whole)
            } else if h.low > low && h.low - low > whole / 2 {
                high.wrapping_sub(whole)
            } else {
                high
            };
            if h.kept {
                self.last_kept = (high, h.low);
            }
            let top = high.wrapping_add(h.low);
            self.last_low = if p.bottom { h.delta[1].min(0) } else { 0 };
            self.last_num = h.num;
            return top.wrapping_add(self.last_low);
        }
        if h.num < self.last_num {
            self.turns = self.turns.wrapping_add(full);
        }
        self.last_num = h.num;
        let n = self.turns.wrapping_add(h.num);
        let Order::Cycle { other, between, steps, .. } = &s.order else {
            return n.wrapping_mul(2) - !h.kept as i32;
        };
        let mut n = if steps.is_empty() { 0 } else { n };
        if !h.kept && n > 0 {
            n -= 1;
        }
        let mut poc = 0i32;
        if n > 0 {
            let len = steps.len() as i32;
            let sum = steps.iter().fold(0i32, |a, &b| a.wrapping_add(b));
            poc = ((n - 1) / len).wrapping_mul(sum);
            poc = steps[..=((n - 1) % len) as usize].iter().fold(poc, |a, &b| a.wrapping_add(b));
        }
        if !h.kept {
            poc = poc.wrapping_add(*other);
        }
        let top = poc.wrapping_add(h.delta[0]);
        self.last_low = between.wrapping_add(h.delta[1]).min(0);
        top.wrapping_add(self.last_low)
    }

    /// The pictures a slice may take from, in the order it counts them.
    fn lists(&mut self, h: &Head, s: &Rc<Sps>) -> Option<[Vec<Ref>; 2]> {
        let mut lists = [Vec::new(), Vec::new()];
        if h.kind == Kind::I {
            return Some(lists);
        }
        if self.kept.is_empty() {
            // It begins in the middle.
            let mut pic = self.fresh(s);
            pic.y.fill(128);
            pic.c.iter_mut().for_each(|c| c.fill(128));
            for l in 0..2 {
                pic.from[l].fill(-1);
                pic.mv[l].fill([0; 2]);
                pic.who[l].fill(0);
            }
            self.kept.push(Kept { pic: Rc::new(pic), num: h.num, long: None });
        }
        let full = 1 << s.num_bits;
        let poc = self.now.as_ref()?.pic.poc;
        let mut short: Vec<&Kept> = self.kept.iter().filter(|k| k.long.is_none()).collect();
        let mut long: Vec<&Kept> = self.kept.iter().filter(|k| k.long.is_some()).collect();
        long.sort_by_key(|k| k.long);
        for (i, list) in lists.iter_mut().enumerate().take(if h.kind == Kind::B { 2 } else { 1 }) {
            if h.kind == Kind::P {
                short.sort_by_key(|k| -age(k.num, h.num, full));
            } else {
                // Those on this side first, the nearest at the front.
                short.sort_by_key(|k| {
                    let d = k.pic.poc as i64 - poc as i64;
                    let d = if i == 0 { -d } else { d };
                    (d < 0, d.abs())
                });
            }
            list.extend(short.iter().chain(&long).map(|k| Ref { pic: k.pic.clone(), long: k.long.is_some() }));
        }
        let same = lists[0].iter().zip(&lists[1]).all(|(a, b)| Rc::ptr_eq(&a.pic, &b.pic));
        if h.kind == Kind::B && lists[1].len() > 1 && same {
            lists[1].swap(0, 1);
        }
        for (l, list) in lists.iter_mut().enumerate() {
            let n = h.active[l];
            list.truncate(n);
            let mut guess = h.num;
            for (at, &(how, v)) in h.moves[l].iter().enumerate().take(n) {
                let (found, is) = if how == 2 {
                    (self.kept.iter().find(|k| k.long == Some(v)), true)
                } else {
                    let v = (v as i64 + 1).rem_euclid(full as i64) as i32;
                    guess = (if how == 0 { guess - v } else { guess + v }).rem_euclid(full);
                    (self.kept.iter().find(|k| k.long.is_none() && k.num == guess), false)
                };
                let Some(k) = found else { continue };
                list.insert(at.min(list.len()), Ref { pic: k.pic.clone(), long: is });
                // It was there before, further back.
                for i in (at + 1..list.len()).rev() {
                    if list[i].long == is && Rc::ptr_eq(&list[i].pic, &k.pic) {
                        list.remove(i);
                    }
                }
                list.truncate(n);
            }
            // Numbers without a picture get one all the same.
            if n > 0 {
                let any = list.first().cloned().or_else(|| self.kept.last().map(|k| Ref { pic: k.pic.clone(), long: k.long.is_some() }))?;
                list.resize(n, any);
            }
        }
        Some(lists)
    }

    /// Makes room by forgetting the oldest.
    fn slide(&mut self, s: &Sps, num: i32, full: i32) {
        while self.kept.len() >= s.refs.max(1) {
            let oldest = (0..self.kept.len()).filter(|&i| self.kept[i].long.is_none()).min_by_key(|&i| age(self.kept[i].num, num, full));
            let gone = self.kept.remove(oldest.unwrap_or(0));
            self.spare.push(gone.pic);
        }
    }

    fn drop_if(&mut self, f: impl Fn(&Kept) -> bool) {
        let (gone, kept) = std::mem::take(&mut self.kept).into_iter().partition(f);
        self.kept = kept;
        self.spare.extend(Vec::into_iter(gone).map(|k: Kept| k.pic));
    }

    /// A picture is read: its edges, and what becomes of it and those before it.
    fn finish(&mut self) {
        let Some(mut now) = self.now.take() else { return };
        self.fill(&mut now);
        deblock::picture(&mut now.pic, &self.mbs, &now.slices, now.s.mono);
        let s = now.s.clone();
        let full = 1 << s.num_bits;
        let mut long = None;
        let anew = now.idr || now.marks.as_ref().is_some_and(|m| m.contains(&Mark::ForgetAll));
        if anew {
            self.release(0);
        }
        if now.idr {
            self.forget();
            if now.long {
                long = Some(0);
                self.most_long = 1;
            }
        } else if let Some(marks) = now.marks.take() {
            for m in marks {
                let that = |n: i32| (now.num - n).rem_euclid(full);
                match m {
                    Mark::Forget(n) => self.drop_if(|k| k.long.is_none() && k.num == that(n)),
                    Mark::ForgetLong(n) => self.drop_if(|k| k.long == Some(n)),
                    Mark::Lengthen(n, to) => {
                        self.drop_if(|k| k.long == Some(to));
                        if let Some(k) = self.kept.iter_mut().find(|k| k.long.is_none() && k.num == that(n)) {
                            k.long = Some(to);
                        }
                    }
                    Mark::Limit(n) => {
                        self.drop_if(|k| k.long.is_some_and(|l| l >= n));
                        self.most_long = n;
                    }
                    Mark::ForgetAll => self.forget(),
                    Mark::KeepLong(to) => {
                        self.drop_if(|k| k.long == Some(to));
                        long = Some(to);
                    }
                }
            }
        }
        if now.kept {
            self.slide(&s, now.num, full);
        }
        if anew && !now.idr {
            // As if it had been the first.
            now.pic.poc = 0;
            now.num = 0;
            self.last_num = 0;
            self.turns = 0;
            self.last_kept = (0, -self.last_low);
        }
        let pic = Rc::new(now.pic);
        if now.kept {
            self.kept.push(Kept { pic: pic.clone(), num: now.num, long });
        }
        self.waiting.push(Ready { pic, pts: now.pts });
        let usual = if s.order == Order::AsRead { 0 } else { s.kept().max(s.refs) };
        self.release(s.reorder.unwrap_or(usual));
    }

    /// Blocks that could not be read are taken from the picture before.
    fn fill(&mut self, now: &mut Now) {
        if self.mbs.iter().all(|m| m.slice != 0) {
            return;
        }
        let old = self.kept.last().map(|k| k.pic.clone());
        let w = now.pic.w;
        for at in (0..self.mbs.len()).filter(|&i| self.mbs[i].slice == 0) {
            let (x, y) = (at % w, at / w);
            let mut copy = |k: usize, n: usize| {
                let to = if k == 0 { &mut now.pic.y } else { &mut now.pic.c[k - 1] };
                for j in 0..n {
                    let from = (y * n + j) * w * n + x * n;
                    match &old {
                        Some(o) => {
                            let o = if k == 0 { &o.y } else { &o.c[k - 1] };
                            to[from..from + n].copy_from_slice(&o[from..from + n]);
                        }
                        None => to[from..from + n].fill(128),
                    }
                }
            };
            copy(0, 16);
            copy(1, 8);
            copy(2, 8);
            Moves::NEW.none(&mut now.pic, at);
        }
    }
}

/// The units in `data`, each after its length.
fn units(mut data: &[u8], length: usize) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let (len, rest) = data.split_at_checked(length).filter(|d| !d.1.is_empty())?;
        let len = len.iter().fold(0, |n, &b| n << 8 | b as usize);
        let (unit, rest) = rest.split_at(len.min(rest.len()));
        data = rest;
        Some(unit)
    })
}

/// The number of a picture as if numbers never began again: those after `now` are from before.
fn age(num: i32, now: i32, full: i32) -> i32 {
    if num > now { num - full } else { num }
}
