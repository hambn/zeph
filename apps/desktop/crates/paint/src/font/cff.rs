//! Fonts whose outlines are written as small programs: CFF, which is also in
//! many OpenType files, and the older type 1. Found in documents mostly.

use super::bytes::u16_at;
use super::names::{COMMON, common, standard};
use crate::path::{Path, Seg, pt};
use std::collections::HashMap;
use std::ops::{Deref, Range};
use std::sync::Arc;
use sys::Map;

type Part = Range<usize>;

/// Things of any length one after another: looked up when they are needed, as
/// a font can have tens of thousands of them.
#[derive(Clone)]
enum Parts {
    At { places: usize, size: usize, n: usize },
    Kept(Vec<Part>),
}

impl Default for Parts {
    fn default() -> Parts {
        Parts::Kept(Vec::new())
    }
}

impl Parts {
    fn len(&self) -> usize {
        match self {
            Parts::At { n, .. } => *n,
            Parts::Kept(v) => v.len(),
        }
    }

    fn get(&self, d: &[u8], i: usize) -> Option<Part> {
        match self {
            Parts::Kept(v) => v.get(i).cloned(),
            Parts::At { places, size, n } if i < *n => {
                let place = |i: usize| Some(d.get(places + i * size..places + (i + 1) * size)?.iter().fold(0, |n, b| n << 8 | *b as usize));
                let base = places + (n + 1) * size - 1;
                let (from, to) = (base + place(i)?, base + place(i + 1)?);
                (from <= to && to <= d.len()).then_some(from..to)
            }
            _ => None,
        }
    }
}

/// A font's own part of a file.
struct Data {
    map: Arc<Map>,
    from: usize,
}

impl Deref for Data {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.map[self.from..]
    }
}

/// What is common to the glyphs of a font, or of a part of it.
#[derive(Default, Clone)]
struct Private {
    subrs: Parts,
    /// How wide a glyph is that doesn't say so, and what is added when it does.
    wide: (f32, f32),
}

pub struct Outlines {
    d: Data,
    glyphs: Parts,
    shared: Parts,
    privates: Vec<Private>,
    /// Where it says which of those a glyph goes by.
    select: Option<usize>,
    names: HashMap<String, u16>,
    /// Glyphs by the numbers that documents know them by, when they have some.
    numbers: Option<HashMap<u16, u16>>,
    codes: Vec<u16>,
    /// From its own units to a size of 1.
    pub scale: [f32; 6],
    old: bool,
}

const USUAL: [f32; 6] = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0];

/// Things of any length one after another, and where that ends.
fn index(d: &[u8], at: usize) -> Option<(Parts, usize)> {
    let n = u16_at(d, at);
    if n == 0 {
        return Some((Parts::default(), at + 2));
    }
    let size = *d.get(at + 2)? as usize;
    if !(1..=4).contains(&size) {
        return None;
    }
    let last = at + 3 + n * size;
    let end = last + size - 1 + d.get(last..last + size)?.iter().fold(0, |n, b| n << 8 | *b as usize);
    Some((Parts::At { places: at + 3, size, n }, end))
}

/// Numbers, and what they are for.
fn dict(d: &[u8]) -> HashMap<u16, Vec<f32>> {
    let (mut out, mut had, mut i) = (HashMap::new(), Vec::new(), 0);
    while let Some(b) = d.get(i).copied() {
        i += 1;
        match b {
            0..=21 => {
                let key = if b == 12 {
                    i += 1;
                    0xc00 | d.get(i - 1).copied().unwrap_or(0) as u16
                } else {
                    b as u16
                };
                out.insert(key, std::mem::take(&mut had));
            }
            28 => {
                had.push(u16_at(d, i) as u16 as i16 as f32);
                i += 2;
            }
            29 => {
                had.push(d.get(i..i + 4).map_or(0, |b| i32::from_be_bytes([b[0], b[1], b[2], b[3]])) as f32);
                i += 4;
            }
            30 => {
                let mut t = String::new();
                'all: while let Some(b) = d.get(i) {
                    i += 1;
                    for n in [b >> 4, b & 15] {
                        match n {
                            0..=9 => t.push((b'0' + n) as char),
                            10 => t.push('.'),
                            11 => t.push('E'),
                            12 => t += "E-",
                            14 => t.push('-'),
                            _ => break 'all,
                        }
                    }
                }
                had.push(t.parse().unwrap_or(0.0));
            }
            32..=246 => had.push(b as f32 - 139.0),
            247..=254 => {
                let more = d.get(i).copied().unwrap_or(0) as f32;
                i += 1;
                had.push(if b < 251 { (b as f32 - 247.0) * 256.0 + more + 108.0 } else { -(b as f32 - 251.0) * 256.0 - more - 108.0 });
            }
            _ => {}
        }
    }
    out
}

impl Outlines {
    /// CFF, either alone or in an OpenType file.
    pub fn cff(d: Vec<u8>) -> Option<Outlines> {
        let from = if d.starts_with(b"OTTO") { super::bytes::tables(&d)?.get(b"CFF ")?.0 } else { 0 };
        Outlines::part(Arc::new(Map::of(d)), from, true)
    }

    /// The part of a file from a place on. `called`: with what its glyphs are
    /// called, which a file with a table of characters does without.
    pub(super) fn part(map: Arc<Map>, from: usize, called: bool) -> Option<Outlines> {
        let named = called;
        // Places in it are counted from its start.
        let d = Data { map, from };
        let (_, at) = index(&d, *d.get(2)? as usize)?;
        let (tops, at) = index(&d, at)?;
        let (strings, at) = index(&d, at)?;
        let (shared, _) = index(&d, at)?;
        let top = dict(&d[tops.get(&d, 0)?]);
        let n = |k: u16| top.get(&k).and_then(|v| v.first()).map(|n| *n as usize);
        let (glyphs, _) = index(&d, n(17)?)?;
        let count = glyphs.len();
        let private = |t: &HashMap<u16, Vec<f32>>| {
            let Some([size, at]) = t.get(&18).map(|v| &v[..]) else { return Private::default() };
            let (size, at) = (*size as usize, *at as usize);
            let own = d.get(at..at + size).map(dict).unwrap_or_default();
            let subrs = own.get(&19).and_then(|v| v.first()).and_then(|o| index(&d, at + *o as usize));
            let one = |k: u16| own.get(&k).and_then(|v| v.first()).copied().unwrap_or(0.0);
            Private { subrs: subrs.map(|s| s.0).unwrap_or_default(), wide: (one(20), one(21)) }
        };
        let matrix = |t: &HashMap<u16, Vec<f32>>| t.get(&0xc07).filter(|m| m.len() == 6).map(|m| std::array::from_fn(|i| m[i]));
        let numbered = top.contains_key(&0xc1e);
        let (mut privates, mut select, mut scale) = (Vec::new(), None, matrix(&top));
        if let Some(at) = n(0xc24) {
            let all = index(&d, at)?.0;
            for i in 0..all.len() {
                let t = dict(&d[all.get(&d, i).unwrap_or_default()]);
                scale = scale.or_else(|| matrix(&t));
                privates.push(private(&t));
            }
            select = Some(n(0xc25)?);
        } else {
            privates.push(private(&top));
        }
        if !named {
            let scale = scale.unwrap_or(USUAL);
            return Some(Outlines { glyphs, shared, privates, select, names: HashMap::new(), numbers: None, codes: Vec::new(), scale, old: false, d });
        }
        // What each glyph is called.
        let mut called: Vec<u16> = Vec::with_capacity(count);
        called.push(0);
        match n(15).unwrap_or(0) {
            0..=2 => called.extend(1..count.min(1 << 16) as u16),
            at => {
                let form = *d.get(at)?;
                let mut i = at + 1;
                while called.len() < count && i < d.len() {
                    let first = u16_at(&d, i);
                    i += 2;
                    let more = match form {
                        0 => 0,
                        1 => *d.get(i)? as usize,
                        _ => u16_at(&d, i),
                    };
                    i += form.min(2) as usize;
                    called.extend((first..=first + more).take(count - called.len()).map(|s| s as u16));
                }
            }
        }
        let mut codes = Vec::new();
        let (mut names, mut numbers) = (HashMap::new(), None);
        if numbered {
            numbers = Some(called.iter().enumerate().map(|(g, c)| (*c, g as u16)).collect());
        } else {
            let usual: Vec<&str> = (0..COMMON).map(common).collect();
            for (g, s) in called.iter().enumerate() {
                let s = *s as usize;
                let name = usual.get(s).map(|s| s.to_string()).or_else(|| Some(String::from_utf8_lossy(&d[strings.get(&d, s - COMMON)?]).into_owned()));
                names.entry(name.unwrap_or_default()).or_insert(g as u16);
            }
            codes = vec![0; 256];
            match n(16).unwrap_or(0) {
                0 | 1 => (0..256).for_each(|c| codes[c] = names.get(standard(c as u8)).copied().unwrap_or(0)),
                at => {
                    let (form, n) = (*d.get(at)?, *d.get(at + 1)? as usize);
                    let mut g = 1u16;
                    let mut end = at + 2 + n;
                    if form & 127 == 0 {
                        for c in d.get(at + 2..at + 2 + n)? {
                            codes[*c as usize] = g;
                            g = g.saturating_add(1);
                        }
                    } else {
                        for r in d.get(at + 2..at + 2 + 2 * n)?.chunks_exact(2) {
                            for c in r[0] as usize..=r[0] as usize + r[1] as usize {
                                if let Some(o) = codes.get_mut(c) {
                                    *o = g;
                                }
                                g = g.saturating_add(1);
                            }
                        }
                        end += n;
                    }
                    if form & 128 != 0 {
                        for i in 0..*d.get(end)? as usize {
                            let (c, s) = (*d.get(end + 1 + i * 3)? as usize, u16_at(&d, end + 2 + i * 3) as u16);
                            codes[c] = called.iter().position(|o| *o == s).unwrap_or(0) as u16;
                        }
                    }
                }
            }
        }
        Some(Outlines { glyphs, shared, privates, select, names, numbers, codes, scale: scale.unwrap_or(USUAL), old: false, d })
    }

    /// Type 1: words that can be read, and behind them what is hidden.
    pub fn type1(d: &[u8]) -> Option<Outlines> {
        // Some still have the headers of the pieces they came in.
        let mut whole = Vec::new();
        if d.first() == Some(&0x80) {
            let mut i = 0;
            while let Some([0x80, 1 | 2, a, b, c, e]) = d.get(i..i + 6) {
                let n = u32::from_le_bytes([*a, *b, *c, *e]) as usize;
                whole.extend_from_slice(&d[(i + 6).min(d.len())..i.saturating_add(6 + n).min(d.len())]);
                i = i.saturating_add(6 + n);
            }
        }
        let d = if whole.is_empty() { d } else { &whole };
        let find = |b: &[u8], w: &[u8], from: usize| b.get(from..)?.windows(w.len()).position(|x| x == w).map(|i| i + from);
        let mut at = find(d, b"eexec", 0)? + 5;
        let open = &d[..at];
        while d.get(at).is_some_and(|c| matches!(c, b' ' | b'\n' | b'\r' | b'\t')) {
            at += 1;
        }
        let hidden = d.get(at..)?;
        let hidden = if hidden.iter().take(4).all(u8::is_ascii_hexdigit) {
            let v: Vec<u8> = hidden.iter().filter_map(|c| (*c as char).to_digit(16)).map(|c| c as u8).collect();
            shown(&v.chunks_exact(2).map(|c| c[0] << 4 | c[1]).collect::<Vec<_>>(), 55665, 4)
        } else {
            shown(hidden, 55665, 4)
        };
        let mut w = Words { b: &hidden, at: 0 };
        let (mut out, mut plain) = (Vec::new(), Some(4));
        let (mut subrs, mut glyphs, mut names) = (Vec::new(), Vec::new(), HashMap::new());
        let (mut two, mut one): (&[u8], &[u8]) = (b"", b"");
        let mut inside = false;
        while let Some(t) = w.next() {
            let n = || std::str::from_utf8(one).ok()?.parse::<usize>().ok();
            match t {
                b"/CharStrings" => inside = true,
                b"RD" | b"-|" => {
                    // "dup 5 23 RD ...", or "/name 23 RD ..."
                    let (Some(n), from) = (n(), w.at + 1) else { continue };
                    let Some(data) = hidden.get(from..from.saturating_add(n)) else { break };
                    w.at = from + n;
                    let start = out.len();
                    match plain {
                        Some(n) => out.extend(shown(data, 4330, n)),
                        None => out.extend(data),
                    }
                    let part = start..out.len();
                    match two {
                        [b'/', name @ ..] => {
                            names.entry(String::from_utf8_lossy(name).into_owned()).or_insert(glyphs.len() as u16);
                            glyphs.push(part);
                        }
                        _ if !inside => {
                            let i = std::str::from_utf8(two).ok().and_then(|t| t.parse::<usize>().ok()).filter(|i| *i < 1 << 16);
                            if let Some(i) = i {
                                if subrs.len() <= i {
                                    subrs.resize(i + 1, 0..0);
                                }
                                // Some have them twice, for old printers.
                                if subrs[i].is_empty() {
                                    subrs[i] = part;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                // Less than none: they aren't hidden once more.
                _ if one == b"/lenIV" => plain = if t.starts_with(b"-") { None } else { std::str::from_utf8(t).ok().and_then(|t| t.parse().ok()).or(Some(4)) },
                b"end" if inside && !glyphs.is_empty() => break,
                _ => {}
            }
            (two, one) = (one, t);
        }
        let mut codes = vec![0u16; 256];
        let scale = find(open, b"/FontMatrix", 0).and_then(|i| {
            let mut w = Words { b: open, at: i + 11 };
            let v: Vec<f32> = (0..8).filter_map(|_| std::str::from_utf8(w.next()?).ok()?.parse().ok()).take(6).collect();
            v.try_into().ok()
        });
        let at = find(open, b"/Encoding", 0);
        let mut w = Words { b: open, at: at.map_or(open.len(), |a| a + 9) };
        if w.next() == Some(b"StandardEncoding") || at.is_none() {
            (0..256).for_each(|c| codes[c] = names.get(standard(c as u8)).copied().unwrap_or(0));
        } else {
            let (mut two, mut one): (&[u8], &[u8]) = (b"", b"");
            while let Some(t) = w.next() {
                if let (b"dup", [b'/', name @ ..]) = (two, t) {
                    let code = std::str::from_utf8(one).unwrap_or("");
                    let code = if let Some(c) = code.strip_prefix("8#") { usize::from_str_radix(c, 8).ok() } else { code.parse().ok() };
                    if let (Some(c), Some(g)) = (code.filter(|c| *c < 256), std::str::from_utf8(name).ok().and_then(|n| names.get(n))) {
                        codes[c] = *g;
                    }
                }
                if t == b"def" || t == b"readonly" {
                    break;
                }
                (two, one) = (one, t);
            }
        }
        if glyphs.is_empty() {
            return None;
        }
        Some(Outlines {
            d: Data { map: Arc::new(Map::of(out)), from: 0 },
            glyphs: Parts::Kept(glyphs),
            shared: Parts::default(),
            privates: vec![Private { subrs: Parts::Kept(subrs), wide: (0.0, 0.0) }],
            select: None,
            names,
            numbers: None,
            codes,
            scale: scale.unwrap_or(USUAL),
            old: true,
        })
    }

    pub fn names(&self) -> impl Iterator<Item = (&str, u16)> {
        self.names.iter().map(|n| (n.0.as_str(), *n.1))
    }

    pub fn named(&self, name: &str) -> Option<u16> {
        self.names.get(name).copied()
    }

    /// What the font itself has for a code.
    pub fn coded(&self, code: u8) -> u16 {
        self.codes.get(code as usize).copied().unwrap_or(0)
    }

    /// The glyph with this number in documents.
    pub fn numbered(&self, n: u16) -> u16 {
        self.numbers.as_ref().map_or(n, |m| m.get(&n).copied().unwrap_or(0))
    }

    pub fn bytes(&self) -> usize {
        self.d.len()
    }

    /// Which of its parts a glyph belongs to.
    fn belongs(&self, g: usize) -> usize {
        let Some(at) = self.select else { return 0 };
        let d = &self.d[..];
        if d.get(at) == Some(&0) {
            return d.get(at + 1 + g).copied().unwrap_or(0) as usize;
        }
        let (mut lo, mut hi) = (0, u16_at(d, at + 1));
        while lo + 1 < hi {
            let m = (lo + hi) / 2;
            if u16_at(d, at + 3 + m * 3) <= g { lo = m } else { hi = m }
        }
        d.get(at + 5 + lo * 3).copied().unwrap_or(0) as usize
    }

    pub fn outline(&self, g: u16) -> Path {
        self.run(g, false).0
    }

    /// How far the next glyph is, for a size of 1.
    pub fn advance(&self, g: u16) -> f32 {
        self.run(g, false).1 * self.scale[0]
    }

    /// `part`: it is one of the two that another letter is made of.
    fn run(&self, g: u16, part: bool) -> (Path, f32) {
        let private = self.privates.get(self.belongs(g as usize));
        let mut r = Run {
            f: self,
            private,
            wide: private.map_or(0.0, |p| p.wide.0),
            path: Path::default(),
            had: Vec::new(),
            x: 0.0,
            y: 0.0,
            open: false,
            hints: 0,
            begun: false,
            kept: [0.0; 32],
            left: 200_000,
            flex: None,
            passed: Vec::new(),
            side: 0.0,
            part,
        };
        if let Some(p) = self.glyphs.get(&self.d, g as usize) {
            if self.old {
                r.old(p, 0);
            } else {
                r.new(p, 0);
            }
        }
        r.close();
        (r.path, r.wide)
    }
}

/// What was hidden by mixing each letter with those before it.
fn shown(d: &[u8], key: u16, before: usize) -> Vec<u8> {
    let mut r = key;
    let v = d.iter().map(|c| {
        let p = c ^ (r >> 8) as u8;
        r = (*c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
        p
    });
    v.skip(before).collect()
}

struct Words<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Words<'a> {
    fn next(&mut self) -> Option<&'a [u8]> {
        let mark = |c: u8| matches!(c, b'[' | b']' | b'{' | b'}' | b'(' | b')' | b'<' | b'>');
        loop {
            let c = *self.b.get(self.at)?;
            if c == b'%' {
                while self.b.get(self.at).is_some_and(|c| !matches!(c, b'\n' | b'\r')) {
                    self.at += 1;
                }
            } else if c.is_ascii_whitespace() || c == 0 || mark(c) {
                self.at += 1;
            } else {
                break;
            }
        }
        let from = self.at;
        self.at += 1;
        while self.b.get(self.at).is_some_and(|c| !c.is_ascii_whitespace() && *c != 0 && *c != b'/' && !mark(*c)) {
            self.at += 1;
        }
        Some(&self.b[from..self.at])
    }
}

/// Follows what a glyph says.
struct Run<'a> {
    f: &'a Outlines,
    private: Option<&'a Private>,
    path: Path,
    had: Vec<f32>,
    x: f32,
    y: f32,
    open: bool,
    hints: usize,
    /// Whether the width, which may come first, is past.
    begun: bool,
    kept: [f32; 32],
    left: usize,
    /// Points of a shallow curve, while there is one.
    flex: Option<Vec<(f32, f32)>>,
    passed: Vec<f32>,
    side: f32,
    wide: f32,
    part: bool,
}

impl Run<'_> {
    fn close(&mut self) {
        if std::mem::take(&mut self.open) {
            self.path.0.push(Seg::Close);
        }
    }

    fn go(&mut self, dx: f32, dy: f32) {
        (self.x, self.y) = (self.x + dx, self.y + dy);
        if let Some(v) = &mut self.flex {
            v.push((self.x, self.y));
            return;
        }
        self.close();
        self.path.0.push(Seg::Move(pt(self.x, self.y)));
        self.open = true;
    }

    fn line(&mut self, dx: f32, dy: f32) {
        (self.x, self.y) = (self.x + dx, self.y + dy);
        self.path.0.push(Seg::Line(pt(self.x, self.y)));
    }

    fn curve(&mut self, v: [f32; 6]) {
        let a = pt(self.x + v[0], self.y + v[1]);
        let b = pt(a.x + v[2], a.y + v[3]);
        (self.x, self.y) = (b.x + v[4], b.y + v[5]);
        self.path.0.push(Seg::Cubic(a, b, pt(self.x, self.y)));
    }

    /// Letters with an accent that are made of two others.
    fn both(&mut self, x: f32, y: f32, base: f32, accent: f32) {
        // Those two are not made of others again: they could go round in circles.
        if self.part {
            return;
        }
        let find = |c: f32| self.f.named(standard(c as u8)).map(|g| self.f.run(g, true).0).unwrap_or_default();
        let (a, b) = (find(base), find(accent));
        self.path.0.extend(a.0);
        let to = |p: crate::path::Pt| pt(p.x + x, p.y + y);
        self.path.0.extend(b.0.into_iter().map(|s| match s {
            Seg::Move(p) => Seg::Move(to(p)),
            Seg::Line(p) => Seg::Line(to(p)),
            Seg::Quad(a, p) => Seg::Quad(to(a), to(p)),
            Seg::Cubic(a, b, p) => Seg::Cubic(to(a), to(b), to(p)),
            Seg::Close => Seg::Close,
        }));
    }

    /// Whether the glyph goes on.
    fn new(&mut self, p: Part, deep: usize) -> bool {
        let d = &self.f.d[p];
        let mut i = 0;
        while let Some(b) = d.get(i).copied() {
            i += 1;
            self.left -= 1;
            if self.left == 0 || self.had.len() > 512 {
                return false;
            }
            // A width comes before what the first of these takes.
            let mut width = |many: usize, had: &mut Vec<f32>, even: bool| {
                if !std::mem::replace(&mut self.begun, true) && (if even { had.len() % 2 == 1 } else { had.len() > many }) {
                    self.wide = self.private.map_or(0.0, |p| p.wide.1) + had.remove(0);
                }
            };
            let mut v = std::mem::take(&mut self.had);
            let n = |i: usize, v: &[f32]| v.get(i).copied().unwrap_or(0.0);
            match b {
                1 | 3 | 18 | 23 => {
                    width(0, &mut v, true);
                    self.hints += v.len() / 2;
                }
                19 | 20 => {
                    width(0, &mut v, true);
                    self.hints += v.len() / 2;
                    i += self.hints.div_ceil(8);
                }
                21 => {
                    width(2, &mut v, false);
                    // Some have more numbers before those that count.
                    let k = v.len().saturating_sub(2);
                    self.go(n(k, &v), n(k + 1, &v));
                }
                22 => {
                    width(1, &mut v, false);
                    self.go(v.last().copied().unwrap_or(0.0), 0.0);
                }
                4 => {
                    width(1, &mut v, false);
                    self.go(0.0, v.last().copied().unwrap_or(0.0));
                }
                5 => v.chunks_exact(2).for_each(|c| self.line(c[0], c[1])),
                6 | 7 => {
                    for (k, l) in v.iter().enumerate() {
                        if (k % 2 == 0) == (b == 6) { self.line(*l, 0.0) } else { self.line(0.0, *l) }
                    }
                }
                8 => v.chunks_exact(6).for_each(|c| self.curve([c[0], c[1], c[2], c[3], c[4], c[5]])),
                24 => {
                    let k = v.len().saturating_sub(2) / 6 * 6;
                    v[..k].chunks_exact(6).for_each(|c| self.curve([c[0], c[1], c[2], c[3], c[4], c[5]]));
                    self.line(n(k, &v), n(k + 1, &v));
                }
                25 => {
                    let k = v.len().saturating_sub(6) / 2 * 2;
                    v[..k].chunks_exact(2).for_each(|c| self.line(c[0], c[1]));
                    self.curve(std::array::from_fn(|i| n(k + i, &v)));
                }
                26 | 27 => {
                    let odd = v.len() % 4;
                    let mut first = if odd > 0 { v[0] } else { 0.0 };
                    for c in v[odd.min(1)..].chunks_exact(4) {
                        let f = std::mem::take(&mut first);
                        self.curve(if b == 26 { [f, c[0], c[1], c[2], 0.0, c[3]] } else { [c[0], f, c[1], c[2], c[3], 0.0] });
                    }
                }
                30 | 31 => {
                    let (many, mut flat) = (v.len() / 4, b == 31);
                    for k in 0..many {
                        let c = &v[k * 4..];
                        let last = if k + 1 == many && v.len() % 4 == 1 { v[v.len() - 1] } else { 0.0 };
                        self.curve(if flat { [c[0], 0.0, c[1], c[2], last, c[3]] } else { [0.0, c[0], c[1], c[2], c[3], last] });
                        flat = !flat;
                    }
                }
                10 | 29 => {
                    let none = Parts::default();
                    let own = if b == 10 { self.private.map_or(&none, |p| &p.subrs) } else { &self.f.shared };
                    let bias = if own.len() < 1240 {
                        107
                    } else if own.len() < 33900 {
                        1131
                    } else {
                        32768
                    };
                    let k = v.pop().unwrap_or(0.0) as i32 + bias;
                    let part = own.get(&self.f.d, k as usize);
                    self.had = v;
                    if deep > 10 || !part.is_none_or(|p| self.new(p, deep + 1)) {
                        return false;
                    }
                    continue;
                }
                11 => {
                    self.had = v;
                    return true;
                }
                14 => {
                    width(if v.len() >= 4 { 4 } else { 0 }, &mut v, false);
                    if v.len() >= 4 {
                        self.close();
                        self.both(v[0], v[1], v[2], v[3]);
                    }
                    return false;
                }
                12 => {
                    let b = d.get(i).copied().unwrap_or(0);
                    i += 1;
                    match b {
                        34 => {
                            self.curve([n(0, &v), 0.0, n(1, &v), n(2, &v), n(3, &v), 0.0]);
                            self.curve([n(4, &v), 0.0, n(5, &v), -n(2, &v), n(6, &v), 0.0]);
                        }
                        35 => {
                            self.curve(std::array::from_fn(|i| n(i, &v)));
                            self.curve(std::array::from_fn(|i| n(i + 6, &v)));
                        }
                        36 => {
                            self.curve([n(0, &v), n(1, &v), n(2, &v), n(3, &v), n(4, &v), 0.0]);
                            self.curve([n(5, &v), 0.0, n(6, &v), n(7, &v), n(8, &v), -(n(1, &v) + n(3, &v) + n(7, &v))]);
                        }
                        37 => {
                            let (dx, dy) = ([0, 2, 4, 6, 8].iter().map(|i| n(*i, &v)).sum::<f32>(), [1, 3, 5, 7, 9].iter().map(|i| n(*i, &v)).sum::<f32>());
                            self.curve(std::array::from_fn(|i| n(i, &v)));
                            let (a, b) = if dx.abs() > dy.abs() { (n(10, &v), -dy) } else { (-dx, n(10, &v)) };
                            self.curve([n(6, &v), n(7, &v), n(8, &v), n(9, &v), a, b]);
                        }
                        _ => {
                            self.sums(b, &mut v);
                            self.had = v;
                        }
                    }
                }
                _ => {
                    self.had = v;
                    i = number(d, i - 1, &mut self.had, false);
                }
            }
        }
        true
    }

    /// Reckoning, which hardly any font does.
    fn sums(&mut self, op: u8, v: &mut Vec<f32>) {
        let b = v.pop().unwrap_or(0.0);
        let mut a = || v.pop().unwrap_or(0.0);
        let r = match op {
            3 => (a() != 0.0 && b != 0.0) as u8 as f32,
            4 => (a() != 0.0 || b != 0.0) as u8 as f32,
            5 => (b == 0.0) as u8 as f32,
            9 => b.abs(),
            10 => a() + b,
            11 => a() - b,
            12 => a() / b,
            14 => -b,
            15 => (a() == b) as u8 as f32,
            18 => return,
            20 => {
                let i = b as usize & 31;
                self.kept[i] = a();
                return;
            }
            21 => self.kept[b as usize & 31],
            22 => {
                let (y, x, no) = (a(), b, a());
                let yes = a();
                if y <= x { yes } else { no }
            }
            23 => 0.5,
            24 => a() * b,
            26 => b.max(0.0).sqrt(),
            27 => {
                v.push(b);
                b
            }
            28 => {
                let first = a();
                v.push(b);
                first
            }
            29 => {
                let i = v.len().saturating_sub(1 + b.max(0.0) as usize);
                v.get(i).copied().unwrap_or(0.0)
            }
            30 => {
                let n = (a().max(0.0) as usize).min(v.len());
                let from = v.len() - n;
                if n > 0 {
                    v[from..].rotate_right((b as i32).rem_euclid(n as i32) as usize);
                }
                return;
            }
            _ => b,
        };
        v.push(r);
    }

    /// The same for type 1, which says things in other words.
    fn old(&mut self, p: Part, deep: usize) -> bool {
        let d = &self.f.d[p];
        let mut i = 0;
        while let Some(b) = d.get(i).copied() {
            i += 1;
            self.left -= 1;
            if self.left == 0 || self.had.len() > 512 {
                return false;
            }
            if b >= 32 {
                i = number(d, i - 1, &mut self.had, true);
                continue;
            }
            let mut v = std::mem::take(&mut self.had);
            let n = |i: usize| v.get(i).copied().unwrap_or(0.0);
            match b {
                4 => self.go(0.0, n(0)),
                5 => self.line(n(0), n(1)),
                6 => self.line(n(0), 0.0),
                7 => self.line(0.0, n(0)),
                8 => self.curve(std::array::from_fn(n)),
                9 => {
                    self.close();
                    // What follows begins with a move.
                }
                10 => {
                    let k = v.pop().unwrap_or(-1.0);
                    let part = self.private.and_then(|p| p.subrs.get(&self.f.d, if k < 0.0 { usize::MAX } else { k as usize }));
                    self.had = v;
                    if deep > 10 || !part.is_none_or(|p| self.old(p, deep + 1)) {
                        return false;
                    }
                }
                11 => {
                    self.had = v;
                    return true;
                }
                13 => (self.x, self.side, self.wide) = (n(0), n(0), n(1)),
                14 => return false,
                21 => self.go(n(0), n(1)),
                22 => self.go(n(0), 0.0),
                30 => self.curve([0.0, n(0), n(1), n(2), n(3), 0.0]),
                31 => self.curve([n(0), 0.0, n(1), n(2), 0.0, n(3)]),
                12 => {
                    let b = d.get(i).copied().unwrap_or(0);
                    i += 1;
                    match b {
                        6 => {
                            self.close();
                            self.both(self.side - n(0) + n(1), n(2), n(3), n(4));
                            return false;
                        }
                        7 => (self.x, self.y, self.side, self.wide) = (n(0), n(1), n(0), n(2)),
                        12 => {
                            let (b, a) = (v.pop().unwrap_or(1.0), v.pop().unwrap_or(0.0));
                            v.push(a / b);
                            self.had = v;
                        }
                        16 => {
                            let (which, many) = (v.pop().unwrap_or(0.0), v.pop().unwrap_or(0.0).max(0.0) as usize);
                            let with = v.split_off(v.len().saturating_sub(many));
                            match which as i32 {
                                1 => self.flex = Some(Vec::new()),
                                0 => {
                                    let p = self.flex.take().unwrap_or_default();
                                    if let [_, a, b, c, e, f, g] = p[..] {
                                        let to = |p: (f32, f32)| pt(p.0, p.1);
                                        self.path.0.push(Seg::Cubic(to(a), to(b), to(c)));
                                        self.path.0.push(Seg::Cubic(to(e), to(f), to(g)));
                                    }
                                    self.passed = vec![self.y, self.x];
                                }
                                2 => {}
                                3 => self.passed = vec![3.0],
                                _ => self.passed = with.into_iter().rev().collect(),
                            }
                            self.had = v;
                        }
                        17 => {
                            v.push(self.passed.pop().unwrap_or(0.0));
                            self.had = v;
                        }
                        33 => (self.x, self.y) = (n(0), n(1)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        true
    }
}

/// A number of a glyph's program, and where it ends.
fn number(d: &[u8], i: usize, to: &mut Vec<f32>, old: bool) -> usize {
    let next = |k: usize| d.get(i + k).copied().unwrap_or(0);
    let (v, n) = match next(0) {
        28 => (i16::from_be_bytes([next(1), next(2)]) as f32, 3),
        b @ 32..=246 => (b as f32 - 139.0, 1),
        b @ 247..=250 => ((b as f32 - 247.0) * 256.0 + next(1) as f32 + 108.0, 2),
        b @ 251..=254 => (-(b as f32 - 251.0) * 256.0 - next(1) as f32 - 108.0, 2),
        255 => {
            let n = i32::from_be_bytes([next(1), next(2), next(3), next(4)]);
            (if old { n as f32 } else { n as f32 / 65536.0 }, 5)
        }
        _ => return i + 1,
    };
    to.push(v);
    i + n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_are_not_made_of_accents() {
        // A line, then an A with an A on it, which it is itself: "0 0 65 65 endchar".
        let program = vec![139, 139, 21, 149, 139, 5, 139, 139, 204, 204, 14];
        let all = Parts::Kept(vec![0..program.len()]);
        let o = Outlines {
            d: Data { map: Arc::new(Map::of(program)), from: 0 },
            glyphs: all,
            shared: Parts::default(),
            privates: Vec::new(),
            select: None,
            names: HashMap::from([(String::from("A"), 0)]),
            numbers: None,
            codes: Vec::new(),
            scale: USUAL,
            old: false,
        };
        assert_eq!(o.outline(0).0.iter().filter(|s| matches!(s, Seg::Line(_))).count(), 3);
    }
}
