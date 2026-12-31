//! The words on the pages. Where a word or a line ends is not written there,
//! so it is seen from where the letters go.

use super::file::{File, LARGEST, find};
use super::read::{Dict, Obj, Reader, is_space};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default)]
struct Font {
    /// Two bytes make a letter.
    wide: bool,
    letters: HashMap<u32, String>,
    /// How far each goes on, for a size of 1.
    widths: HashMap<u32, f32>,
    width: f32,
    /// Letters without a word about them are as usual.
    usual: bool,
    /// Nothing says how its letters are numbered.
    own: bool,
}

const MOST_LETTERS: usize = 100_000;

impl Font {
    fn read(f: &File, d: &Dict) -> Font {
        let mut font = Font { wide: d.get("Subtype").and_then(Obj::name) == Some("Type0"), width: 0.5, ..Font::default() };
        if font.wide {
            let inner = f.list(d.get("DescendantFonts")).and_then(|v| f.dict(v.first())).unwrap_or_default();
            font.width = f.number(inner.get("DW")).unwrap_or(1000.0) / 1000.0;
            font.wide_widths(&f.list(inner.get("W")).unwrap_or_default(), f);
        } else {
            let scale = match f.list(d.get("FontMatrix")) {
                Some(m) => m.first().and_then(Obj::number).unwrap_or(0.001),
                None => 0.001,
            };
            let first = f.number(d.get("FirstChar")).unwrap_or(0.0) as u32;
            for (i, w) in f.list(d.get("Widths")).unwrap_or_default().iter().take(256).enumerate() {
                font.widths.insert(first.saturating_add(i as u32), f.number(Some(w)).unwrap_or(500.0) * scale);
            }
            font.usual = true;
            font.own = d.get("Encoding").is_none();
            if let Some(e) = f.dict(d.get("Encoding")) {
                let mut at = 0;
                for o in f.list(e.get("Differences")).unwrap_or_default().iter().take(1000) {
                    match o {
                        Obj::Number(n) => at = *n as u32,
                        Obj::Name(n) => {
                            font.letters.insert(at, named(n));
                            at = at.saturating_add(1);
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(Obj::Ref(id)) = d.get("ToUnicode")
            && let Some((_, map)) = f.stream(*id)
        {
            font.map(&map);
        }
        font
    }

    /// "[3 [500 600] 10 20 700]"
    fn wide_widths(&mut self, w: &[Obj], f: &File) {
        let mut i = 0;
        while let Some(from) = w.get(i).and_then(Obj::number) {
            let from = from as u32;
            match f.real(w.get(i + 1)) {
                Some(Obj::List(v)) => {
                    for (k, w) in v.iter().enumerate().take(MOST_LETTERS) {
                        self.widths.insert(from.saturating_add(k as u32), w.number().unwrap_or(1000.0) / 1000.0);
                    }
                    i += 2;
                }
                Some(Obj::Number(to)) => {
                    let much = w.get(i + 2).and_then(Obj::number).unwrap_or(1000.0) / 1000.0;
                    (from..=to as u32).take(65536).for_each(|c| {
                        self.widths.insert(c, much);
                    });
                    i += 3;
                }
                _ => return,
            }
            if self.widths.len() > MOST_LETTERS {
                return;
            }
        }
    }

    /// Which letters its numbers stand for.
    fn map(&mut self, b: &[u8]) {
        let mut r = Reader::new(b);
        let mut had: Vec<Obj> = Vec::new();
        let code = |b: &[u8]| b.iter().take(4).fold(0u32, |n, c| n << 8 | *c as u32);
        let said = |b: &[u8]| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>());
        while let Some(o) = r.next(false, 0) {
            let Obj::Word(w) = &o else {
                if had.len() < 1 << 18 {
                    had.push(o);
                }
                continue;
            };
            match w.as_str() {
                "endbfchar" => {
                    for p in had.chunks_exact(2) {
                        if let [Obj::Text(a), Obj::Text(b)] = p {
                            self.letters.insert(code(a), said(b));
                        }
                    }
                }
                "endbfrange" => {
                    for p in had.chunks_exact(3) {
                        let [Obj::Text(a), Obj::Text(b), to] = p else { continue };
                        let (a, b) = (code(a), code(b));
                        for (i, c) in (a..=b).take(65536).enumerate() {
                            let t = match to {
                                Obj::Text(t) => {
                                    let mut u: Vec<u16> = t.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                                    if let Some(l) = u.last_mut() {
                                        *l = l.wrapping_add(i as u16);
                                    }
                                    String::from_utf16_lossy(&u)
                                }
                                Obj::List(v) => match v.get(i) {
                                    Some(Obj::Text(t)) => said(t),
                                    _ => break,
                                },
                                _ => break,
                            };
                            self.letters.insert(c, t);
                        }
                        if self.letters.len() > MOST_LETTERS {
                            return;
                        }
                    }
                }
                _ => {}
            }
            had.clear();
        }
    }

    fn letter(&self, c: u32, out: &mut String) {
        if let Some(t) = self.letters.get(&c) {
            t.chars().for_each(|c| put(c, out));
        } else if self.usual && c < 256 {
            match c as u8 {
                // Where TeX has these.
                c @ 11..=15 if self.own => *out += ["ff", "fi", "fl", "ffi", "ffl"][c as usize - 11],
                c @ 0x80..=0x9f => put(
                    [
                        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
                        ' ', 'ž', 'Ÿ',
                    ][c as usize - 0x80],
                    out,
                ),
                c => put(c as char, out),
            }
        }
    }
}

pub(super) fn put(c: char, out: &mut String) {
    match c {
        'ﬀ' => *out += "ff",
        'ﬁ' => *out += "fi",
        'ﬂ' => *out += "fl",
        'ﬃ' => *out += "ffi",
        'ﬄ' => *out += "ffl",
        '\u{ad}' | '\u{200b}' | '\u{feff}' | '\u{fffd}' => {}
        '\u{a0}' => out.push(' '),
        c if c.is_control() => {}
        '\u{fef5}'..='\u{fefc}' => *out += ["لآ", "لأ", "لإ", "لا"][(c as usize - 0xfef5) / 2],
        // One letter in two alphabets, and programs mix them.
        'ي' => out.push('ی'),
        'ك' => out.push('ک'),
        '\u{fb56}'..='\u{fbff}' | '\u{fe80}'..='\u{fef4}' => match alone(c) {
            Some(l) => put(l, out),
            None => out.push(c),
        },
        c => out.push(c),
    }
}

/// The letter with a name like "eacute", "uni00E9" or "f_i".
pub fn named(n: &str) -> String {
    let n = n.split('.').next().unwrap_or("");
    if n.contains('_') {
        return n.split('_').map(named).collect();
    }
    let code = n
        .strip_prefix("uni")
        .or_else(|| n.strip_prefix('u'))
        .filter(|h| h.len() >= 4)
        .and_then(|h| u32::from_str_radix(h.get(..h.len().min(6))?, 16).ok())
        .and_then(char::from_u32);
    if let Some(c) = code {
        return c.into();
    }
    const NAMES: &[(&str, &str)] = &[
        ("space", " "),
        ("period", "."),
        ("comma", ","),
        ("hyphen", "-"),
        ("endash", "–"),
        ("emdash", "—"),
        ("minus", "-"),
        ("colon", ":"),
        ("semicolon", ";"),
        ("zero", "0"),
        ("one", "1"),
        ("two", "2"),
        ("three", "3"),
        ("four", "4"),
        ("five", "5"),
        ("six", "6"),
        ("seven", "7"),
        ("eight", "8"),
        ("nine", "9"),
        ("parenleft", "("),
        ("parenright", ")"),
        ("bracketleft", "["),
        ("bracketright", "]"),
        ("braceleft", "{"),
        ("braceright", "}"),
        ("slash", "/"),
        ("backslash", "\\"),
        ("quoteright", "’"),
        ("quoteleft", "‘"),
        ("quotedblleft", "“"),
        ("quotedblright", "”"),
        ("quotesingle", "'"),
        ("quotedbl", "\""),
        ("exclam", "!"),
        ("question", "?"),
        ("at", "@"),
        ("numbersign", "#"),
        ("dollar", "$"),
        ("percent", "%"),
        ("ampersand", "&"),
        ("asterisk", "*"),
        ("plus", "+"),
        ("equal", "="),
        ("less", "<"),
        ("greater", ">"),
        ("underscore", "_"),
        ("bar", "|"),
        ("asciitilde", "~"),
        ("asciicircum", "^"),
        ("bullet", "•"),
        ("ellipsis", "…"),
        ("degree", "°"),
        ("section", "§"),
        ("Euro", "€"),
        ("sterling", "£"),
        ("germandbls", "ß"),
        ("ae", "æ"),
        ("AE", "Æ"),
        ("oe", "œ"),
        ("OE", "Œ"),
        ("dotlessi", "ı"),
        ("ff", "ff"),
        ("fi", "fi"),
        ("fl", "fl"),
        ("ffi", "ffi"),
        ("ffl", "ffl"),
    ];
    if let Some(l) = NAMES.iter().find(|l| l.0 == n) {
        return l.1.into();
    }
    /// What the accent is called, letters with it, and those without.
    const ACCENTS: [(&str, &str, &str); 12] = [
        ("acute", "áéíóúýćńśźÁÉÍÓÚÝĆŃŚŹ", "aeiouycnszAEIOUYCNSZ"),
        ("grave", "àèìòùÀÈÌÒÙ", "aeiouAEIOU"),
        ("dieresis", "äëïöüÿÄËÏÖÜ", "aeiouyAEIOU"),
        ("circumflex", "âêîôûÂÊÎÔÛ", "aeiouAEIOU"),
        ("tilde", "ãõñÃÕÑ", "aonAON"),
        ("caron", "čšžřěďťňČŠŽŘĚĎŤŇ", "cszredtnCSZREDTN"),
        ("cedilla", "çşÇŞ", "csCS"),
        ("ring", "åůÅŮ", "auAU"),
        ("ogonek", "ąęĄĘ", "aeAE"),
        ("breve", "ăğĂĞ", "agAG"),
        ("slash", "øłØŁ", "olOL"),
        ("hungarumlaut", "őűŐŰ", "ouOU"),
    ];
    let mut c = n.chars();
    match (c.next(), c.as_str()) {
        (Some(l), "") => l.into(),
        (Some(_), _) if super::names::letter(n).is_some() => super::names::letter(n).into_iter().collect(),
        // A letter whose accent is not known is better than none.
        (Some(l), rest) => {
            ACCENTS.iter().find(|a| a.0 == rest).map_or_else(String::new, |a| a.2.chars().position(|b| b == l).and_then(|i| a.1.chars().nth(i)).unwrap_or(l).into())
        }
        _ => String::new(),
    }
}

// ---- pages -------------------------------------------------------------------

type Matrix = [f32; 6];
const SAME: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// First `a`, then `b`.
fn times(a: &Matrix, b: &Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[derive(Clone)]
struct State {
    page: Matrix,
    font: Option<Rc<Font>>,
    size: f32,
    /// Between letters, between words, how wide they are drawn and how far
    /// apart lines are.
    letters: f32,
    words: f32,
    stretch: f32,
    lines: f32,
}

struct Pages<'a> {
    f: &'a File<'a>,
    fonts: HashMap<u32, Rc<Font>>,
    out: String,
    most: usize,
    /// The line that is being put together, and where its letters are.
    line: String,
    spots: Vec<Spot>,
    /// Where the last letter ended.
    end: Option<(f32, f32)>,
    steps: usize,
    over: &'a dyn Fn() -> bool,
    /// How many letters each page has.
    letters: Vec<usize>,
}

impl Pages<'_> {
    fn full(&self) -> bool {
        self.out.len() >= self.most || self.steps == 0 || (self.over)()
    }

    fn tree(&mut self, node: &Obj, above: Option<&Obj>, deep: usize, left: &mut usize) {
        if deep > 30 || *left == 0 || self.full() {
            return;
        }
        *left -= 1;
        let Some(d) = self.f.dict(Some(node)) else { return };
        let own = d.get("Resources").or(above);
        if let Some(v) = self.f.list(d.get("Kids")) {
            v.iter().for_each(|k| self.tree(k, own, deep + 1, left));
            return;
        }
        let ids: Vec<Obj> = match d.get("Contents") {
            Some(Obj::List(v)) => v.clone(),
            Some(r @ Obj::Ref(_)) => self.f.list(Some(r)).unwrap_or_else(|| vec![r.clone()]),
            _ => Vec::new(),
        };
        let mut all = Vec::new();
        for o in ids {
            if let Obj::Ref(id) = o
                && let Some((_, data)) = self.f.stream(id)
            {
                all.extend(data);
                all.push(b'\n');
            }
            if all.len() > LARGEST {
                break;
            }
        }
        let with = self.f.dict(own).unwrap_or_default();
        self.end = None;
        let from = self.out.len();
        self.run(&all, &with, SAME, 0);
        self.close();
        self.letters.push(self.out[from..].chars().filter(|c| c.is_alphanumeric()).count());
    }

    /// The line is whole.
    fn close(&mut self) {
        if self.line.is_empty() {
            return;
        }
        if self.line.chars().any(leftward) {
            turned(&self.line, &mut self.spots, &mut self.out);
        } else {
            self.out += &self.line;
        }
        self.out.push('\n');
        self.line.clear();
        self.spots.clear();
    }

    fn font(&mut self, with: &Dict, name: &str) -> Option<Rc<Font>> {
        let fonts = self.f.dict(with.get("Font"))?;
        let o = fonts.get(name)?;
        let Obj::Ref(id) = o else { return Some(Rc::new(Font::read(self.f, &self.f.dict(Some(o))?))) };
        if let Some(f) = self.fonts.get(id) {
            return Some(f.clone());
        }
        let f = Rc::new(Font::read(self.f, &self.f.dict(Some(o))?));
        self.fonts.insert(*id, f.clone());
        Some(f)
    }

    /// Do what a page says, as far as it is about letters.
    fn run(&mut self, b: &[u8], with: &Dict, page: Matrix, deep: usize) {
        let mut r = Reader::new(b);
        let mut s = State { page, font: None, size: 1.0, letters: 0.0, words: 0.0, stretch: 1.0, lines: 0.0 };
        let (mut kept, mut had): (Vec<State>, Vec<Obj>) = (Vec::new(), Vec::new());
        let (mut line, mut at) = (SAME, SAME);
        while let Some(o) = r.next(false, 0) {
            let Obj::Word(w) = &o else {
                // More than anything takes: this is no page.
                if had.len() < 1000 {
                    had.push(o);
                }
                continue;
            };
            self.steps = self.steps.saturating_sub(1);
            if self.steps % 256 == 0 && self.full() {
                return;
            }
            let n = |i: usize| had.get(i).and_then(Obj::number).unwrap_or(0.0);
            let six = || [n(0), n(1), n(2), n(3), n(4), n(5)];
            match w.as_str() {
                "q" if kept.len() < 200 => kept.push(s.clone()),
                "Q" => s = kept.pop().unwrap_or(s),
                "cm" => s.page = times(&six(), &s.page),
                "BT" => (line, at) = (SAME, SAME),
                "Tf" => {
                    s.font = had.first().and_then(Obj::name).and_then(|f| self.font(with, f));
                    s.size = n(1);
                }
                "Tc" => s.letters = n(0),
                "Tw" => s.words = n(0),
                "Tz" => s.stretch = n(0) / 100.0,
                "TL" => s.lines = n(0),
                "Tm" => (line, at) = (six(), six()),
                "Td" | "TD" => {
                    if w == "TD" {
                        s.lines = -n(1);
                    }
                    line = times(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &line);
                    at = line;
                }
                "T*" | "'" | "\"" => {
                    line = times(&[1.0, 0.0, 0.0, 1.0, 0.0, -s.lines], &line);
                    at = line;
                    if w != "T*"
                        && let Some(Obj::Text(t)) = had.last()
                    {
                        self.show(t, &s, &mut at);
                    }
                }
                "Tj" => {
                    if let Some(Obj::Text(t)) = had.last() {
                        self.show(t, &s, &mut at);
                    }
                }
                "TJ" => {
                    if let Some(Obj::List(v)) = had.last() {
                        for o in v {
                            match o {
                                Obj::Text(t) => self.show(t, &s, &mut at),
                                Obj::Number(n) => at = times(&[1.0, 0.0, 0.0, 1.0, -*n as f32 / 1000.0 * s.size * s.stretch, 0.0], &at),
                                _ => {}
                            }
                        }
                    }
                }
                "Do" if deep < 5 => {
                    let inner = had.first().and_then(Obj::name).and_then(|x| self.f.dict(with.get("XObject"))?.get(x).cloned());
                    if let Some(Obj::Ref(id)) = inner
                        && self.f.dict(inner.as_ref()).is_some_and(|d| d.get("Subtype").and_then(Obj::name) == Some("Form"))
                        && let Some((d, data)) = self.f.stream(id)
                    {
                        let m = self.f.list(d.get("Matrix")).filter(|m| m.len() == 6).map_or(SAME, |m| std::array::from_fn(|i| m[i].number().unwrap_or(0.0)));
                        let own = self.f.dict(d.get("Resources"));
                        self.run(&data, own.as_ref().unwrap_or(with), times(&m, &s.page), deep + 1);
                    }
                }
                // A picture within the page: past its data.
                "ID" => {
                    let mut i = r.at;
                    while let Some(e) = find(b, b"EI", i) {
                        i = e + 2;
                        if is_space(b[e - 1]) && b.get(i).is_none_or(|c| is_space(*c)) {
                            break;
                        }
                    }
                    r.at = i.max(r.at);
                }
                _ => {}
            }
            had.clear();
        }
    }

    fn show(&mut self, t: &[u8], s: &State, at: &mut Matrix) {
        let Some(font) = &s.font else { return };
        if t.is_empty() {
            return;
        }
        let m = times(at, &s.page);
        let along = m[0].hypot(m[1]).max(1e-6);
        let high = (m[2].hypot(m[3]) * s.size).abs().max(1e-6);
        let (mut said, mut spots) = (String::new(), Vec::new());
        let begin = (m[4] * m[0] + m[5] * m[1]) / along;
        let mut wide = 0.0;
        for c in t.chunks(if font.wide { 2 } else { 1 }) {
            let c = c.iter().fold(0u32, |n, c| n << 8 | *c as u32);
            let from = said.len();
            font.letter(c, &mut said);
            let own = font.widths.get(&c).unwrap_or(&font.width) * s.size;
            let place = |w: f32| begin + w * s.stretch * along;
            spots.push(Spot { from: place(wide), to: place(wide + own), high, at: from, end: said.len() });
            wide += own + s.letters + if c == 32 && !font.wide { s.words } else { 0.0 };
        }
        if let Some((x, y)) = self.end {
            let (dx, dy) = (m[4] - x, m[5] - y);
            let (on, off) = ((dx * m[0] + dy * m[1]) / along, (dy * m[0] - dx * m[1]) / along);
            let back = on < -high * 2.0 && !self.line.chars().chain(said.chars()).any(leftward);
            if off.abs() > high * 0.6 || back || self.line.len() > 1 << 14 {
                self.close();
            } else if on > high * 0.17 && !self.line.bytes().last().is_none_or(is_space) {
                self.line.push(' ');
            }
        }
        let had = self.line.len();
        self.spots.extend(spots.into_iter().map(|p| Spot { at: p.at + had, end: p.end + had, ..p }));
        self.line += &said;
        *at = times(&[1.0, 0.0, 0.0, 1.0, wide * s.stretch, 0.0], at);
        let m = times(at, &s.page);
        self.end = Some((m[4], m[5]));
    }
}

// ---- from right to left ------------------------------------------------------

/// A letter on a page: from where to where along its line, how high it is, and
/// what it is in the text of the line.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) high: f32,
    pub(super) at: usize,
    pub(super) end: usize,
}

/// Hebrew, Arabic and Persian letters. Their numbers go the other way.
fn leftward(c: char) -> bool {
    matches!(c as u32, 0x590..=0x65f | 0x66a..=0x6ef | 0x6fa..=0x77f | 0xfb1d..=0xfdff | 0xfe70..=0xfefc)
}

/// A line that is read from right to left, as it is read. On the page its
/// letters may come in any order, so it goes by where they are.
pub(super) fn turned(line: &str, spots: &mut Vec<Spot>, out: &mut String) {
    spots.retain(|p| p.at < p.end);
    // Of two in one place, the later is further to the right.
    spots.sort_by(|a, b| b.from.total_cmp(&a.from).then(b.at.cmp(&a.at)));
    // From the right. Nothing stands for a gap.
    let mut all: Vec<&str> = Vec::with_capacity(spots.len() + 16);
    let mut last: Option<f32> = None;
    for p in spots.iter() {
        if last.is_some_and(|l| l - p.to > p.high * 0.17) {
            all.push(" ");
        }
        last = Some(p.from);
        all.push(&line[p.at..p.end]);
    }
    let is = |s: &str, f: fn(char) -> bool| s.chars().any(f);
    let space = |s: &str| s.trim().is_empty();
    // Words and numbers that go the other way are turned back, several words
    // in a row as one.
    let mut i = 0;
    while i < all.len() {
        if !is(all[i], |c| c.is_alphanumeric() && !leftward(c)) {
            // Drawn as it looks, which is the other one of the pair.
            const PAIRS: [&str; 8] = ["(", ")", "[", "]", "«", "»", "<", ">"];
            if let Some(k) = PAIRS.iter().position(|p| *p == all[i]) {
                all[i] = PAIRS[k ^ 1];
            }
            i += 1;
            continue;
        }
        let (mut to, mut k) = (i + 1, i + 1);
        let mut words = is(all[i], |c| c.is_alphabetic());
        while k < all.len() && !is(all[k], leftward) {
            let gap = space(all[k - 1]);
            if is(all[k], char::is_alphanumeric) {
                let word = is(all[k], |c| c.is_alphabetic());
                if gap && !(words || all[k..].iter().take_while(|s| !space(s) && !is(s, leftward)).any(|s| is(s, |c| c.is_alphabetic()))) {
                    break;
                }
                words |= word;
                to = k + 1;
            }
            k += 1;
        }
        all[i..to].reverse();
        i = to;
    }
    for s in all {
        if !space(s) || !out.ends_with([' ', '\n']) {
            *out += s;
        }
    }
}

/// The letter that one of its joined forms is for.
pub(super) fn alone(c: char) -> Option<char> {
    const LETTERS: &str = "ءآأؤإئابةتثجحخدذرزسشصضطظعغفقكلمنهوىي";
    Some(match c as u32 {
        0xfe80..=0xfef4 => {
            let mut at = 0xfe80;
            LETTERS.chars().find(|l| {
                at += if *l == 'ء' {
                    1
                } else if "آأؤإاةدذرزوى".contains(*l) {
                    2
                } else {
                    4
                };
                (c as u32) < at
            })?
        }
        0xfb56..=0xfb59 => 'پ',
        0xfb7a..=0xfb7d => 'چ',
        0xfb8a..=0xfb8b => 'ژ',
        0xfb8e..=0xfb91 => 'ک',
        0xfb92..=0xfb95 => 'گ',
        0xfbfc..=0xfbff => 'ی',
        _ => return None,
    })
}

/// All words, line by line, up to so many bytes. None when they can't be read,
/// as when it is locked with a password.
pub fn text(b: &[u8], most: usize, over: &dyn Fn() -> bool) -> Option<String> {
    read(b, most, over).map(|r| r.0)
}

/// How many letters each page has, as far as they were counted. A page that is
/// a picture has none.
pub fn letters(b: &[u8], over: &dyn Fn() -> bool) -> Option<Vec<usize>> {
    read(b, 4 << 20, over).map(|r| r.1)
}

fn read(b: &[u8], most: usize, over: &dyn Fn() -> bool) -> Option<(String, Vec<usize>)> {
    if !b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return None;
    }
    let f = File::open(b, over)?;
    let pages = f.root()?.get("Pages")?.clone();
    let mut p = Pages { f: &f, fonts: HashMap::new(), out: String::new(), most, line: String::new(), spots: Vec::new(), end: None, steps: 5_000_000, over, letters: Vec::new() };
    p.tree(&pages, None, 0, &mut 20_000);
    p.close();
    Some((p.out, p.letters))
}
