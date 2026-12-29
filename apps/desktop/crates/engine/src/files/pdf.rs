//! The words in a PDF.
//!
//! Only as much of the format as that takes: its objects, how pages hang
//! together, and what the letters of each font stand for. Where a word or a
//! line ends is not written there, so it is seen from where the letters go.

mod info;
pub use info::info;

use std::collections::HashMap;
use std::rc::Rc;
use sys::inflate::zlib;

#[derive(Clone, Debug, PartialEq)]
enum Obj {
    /// Places in a large file need all of these digits.
    Number(f64),
    Name(String),
    Text(Vec<u8>),
    List(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// Any other word, such as one that says what to do.
    Word(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Dict(Vec<(String, Obj)>);

impl Dict {
    fn get(&self, key: &str) -> Option<&Obj> {
        self.0.iter().find(|e| e.0 == key).map(|e| &e.1)
    }
}

impl Obj {
    fn number(&self) -> Option<f32> {
        if let Obj::Number(n) = self { Some(*n as f32) } else { None }
    }
    fn whole(&self) -> Option<u64> {
        if let Obj::Number(n) = self { (*n >= 0.0).then_some(*n as u64) } else { None }
    }
    fn name(&self) -> Option<&str> {
        if let Obj::Name(n) = self { Some(n) } else { None }
    }
}

// ---- reading what is written -------------------------------------------------

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

fn is_space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_mark(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn skip(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'%' {
                while self.peek().is_some_and(|c| c != b'\n' && c != b'\r') {
                    self.at += 1;
                }
            } else if is_space(c) {
                self.at += 1;
            } else {
                return;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let from = self.at;
        while self.peek().is_some_and(|c| !is_space(c) && !is_mark(c)) {
            self.at += 1;
        }
        &self.b[from..self.at]
    }

    /// The next thing. In what a page does, two numbers and an R are no reference.
    fn next(&mut self, refs: bool, deep: usize) -> Option<Obj> {
        self.skip();
        let c = self.peek()?;
        match c {
            b'/' => {
                self.at += 1;
                let w = self.word();
                let mut name = Vec::with_capacity(w.len());
                let mut i = 0;
                while i < w.len() {
                    match (w[i], w.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
                        (b'#', Some(c)) => {
                            name.push(c);
                            i += 3;
                        }
                        (c, _) => {
                            name.push(c);
                            i += 1;
                        }
                    }
                }
                Some(Obj::Name(String::from_utf8_lossy(&name).into_owned()))
            }
            b'(' => Some(Obj::Text(self.text())),
            b'<' if self.b.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut d = Dict::default();
                while deep < 40 {
                    match self.next(refs, deep + 1)? {
                        Obj::Name(k) => match self.next(refs, deep + 1)? {
                            Obj::Word(w) if w == ">" => break,
                            v => d.0.push((k, v)),
                        },
                        Obj::Word(w) if w == ">" => break,
                        _ => {}
                    }
                }
                Some(Obj::Dict(d))
            }
            b'<' => {
                self.at += 1;
                let from = self.at;
                while self.peek().is_some_and(|c| c != b'>') {
                    self.at += 1;
                }
                let v = hex(&self.b[from..self.at]);
                self.at += 1;
                Some(Obj::Text(v))
            }
            b'>' => {
                self.at += 1 + (self.b.get(self.at + 1) == Some(&b'>')) as usize;
                Some(Obj::Word(">".into()))
            }
            b'[' => {
                self.at += 1;
                let mut v = Vec::new();
                while deep < 40 {
                    match self.next(refs, deep + 1)? {
                        Obj::Word(w) if w == "]" => break,
                        // It was not closed.
                        Obj::Word(w) if w == ">" || w == "endobj" => break,
                        o => v.push(o),
                    }
                }
                Some(Obj::List(v))
            }
            c if is_mark(c) => {
                self.at += 1;
                Some(Obj::Word((c as char).into()))
            }
            _ => {
                let w = self.word();
                let Some(n) = number(w) else { return Some(Obj::Word(String::from_utf8_lossy(w).into_owned())) };
                let whole = w.iter().all(u8::is_ascii_digit);
                if refs && whole && let Some(id) = self.reference(w.len()) {
                    return Some(Obj::Ref(id));
                }
                Some(Obj::Number(n))
            }
        }
    }

    /// "12 0 R", with the first number just read.
    fn reference(&mut self, len: usize) -> Option<u32> {
        let id = std::str::from_utf8(&self.b[self.at - len..self.at]).ok()?.parse().ok()?;
        let mut r = Reader { b: self.b, at: self.at };
        r.skip();
        let digits = r.word();
        if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        r.skip();
        if r.word() != b"R" {
            return None;
        }
        self.at = r.at;
        Some(id)
    }

    /// "(like (this) \(or that\))"
    fn text(&mut self) -> Vec<u8> {
        self.at += 1;
        let (mut out, mut open) = (Vec::new(), 1);
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(c) = self.peek() else { break };
                    self.at += 1;
                    match c {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'\r' => self.at += (self.peek() == Some(b'\n')) as usize,
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut n = (c - b'0') as u32;
                            for _ in 0..2 {
                                let Some(c @ b'0'..=b'7') = self.peek() else { break };
                                n = n * 8 + (c - b'0') as u32;
                                self.at += 1;
                            }
                            out.push(n as u8);
                        }
                        c => out.push(c),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(c);
        }
        out
    }
}

fn number(w: &[u8]) -> Option<f64> {
    if !matches!(w.first()?, b'0'..=b'9' | b'+' | b'-' | b'.') {
        return None;
    }
    let t = std::str::from_utf8(w).ok()?;
    t.parse().ok().or_else(|| t.trim_start_matches('-').parse().ok().map(|n: f64| -n)).filter(|n: &f64| n.is_finite())
}

fn hex(b: &[u8]) -> Vec<u8> {
    let d: Vec<u8> = b.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
    d.chunks(2).map(|c| c[0] << 4 | c.get(1).unwrap_or(&0)).collect()
}

// ---- the file ----------------------------------------------------------------

/// Where an object is: in the file, or in one of the packed pieces.
#[derive(Clone, Copy)]
struct Place {
    piece: Option<usize>,
    at: usize,
}

struct File<'a> {
    b: &'a [u8],
    pieces: Vec<Vec<u8>>,
    places: HashMap<u32, Place>,
}

/// What unpacked data may come to, all together for one of them.
const LARGEST: usize = 24 << 20;

fn find(b: &[u8], w: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while let Some(n) = b.get(i..)?.iter().position(|c| *c == w[0]) {
        i += n;
        if b[i..].starts_with(w) {
            return Some(i);
        }
        i += 1;
    }
    None
}

impl<'a> File<'a> {
    fn open(b: &'a [u8], over: &dyn Fn() -> bool) -> Option<File<'a>> {
        let mut f = File { b, pieces: Vec::new(), places: HashMap::new() };
        let (mut i, mut packed) = (0, Vec::new());
        while let Some(at) = find(b, b"obj", i) {
            i = at + 3;
            // "12 0 obj"
            let before = |mut e: usize| {
                while e > 0 && is_space(b[e - 1]) {
                    e -= 1;
                }
                let end = e;
                while e > 0 && end - e < 10 && b[e - 1].is_ascii_digit() {
                    e -= 1;
                }
                Some((e, std::str::from_utf8(&b[e..end]).ok()?.parse::<u32>().ok()?))
            };
            let Some((_, id)) = before(at).filter(|g| g.0 < at).and_then(|g| before(g.0)) else { continue };
            f.places.insert(id, Place { piece: None, at: i });
            let mut r = Reader { b, at: i };
            r.skip();
            if b.get(r.at..r.at + 2) != Some(b"<<") {
                continue;
            }
            let Some(Obj::Dict(d)) = r.next(true, 0) else { continue };
            i = r.at;
            r.skip();
            if !b[r.at..].starts_with(b"stream") {
                continue;
            }
            // Past what is in it, which may look like anything.
            let long = d.get("Length").and_then(Obj::number).map_or(0, |n| n as usize);
            i = r.at + 6;
            if b.get(i + long..).is_some_and(|b| b[..b.len().min(12)].windows(3).any(|w| w == b"end")) {
                i += long;
            } else if let Some(e) = find(b, b"endstream", i) {
                i = e + 9;
            }
            if d.get("Type").and_then(Obj::name) == Some("ObjStm") {
                packed.push(id);
            }
            if over() {
                return None;
            }
        }
        // What is in pieces was often written later than what is not.
        let mut all = 0;
        for id in packed {
            let Some((d, data)) = f.stream(id) else { continue };
            all += data.len();
            if all > LARGEST * 3 || over() {
                break;
            }
            let count = f.number(d.get("N")).unwrap_or(0.0) as usize;
            let first = f.number(d.get("First")).unwrap_or(0.0) as usize;
            let mut r = Reader { b: &data, at: 0 };
            for _ in 0..count {
                let (Some(Obj::Number(id)), Some(Obj::Number(at))) = (r.next(false, 0), r.next(false, 0)) else { break };
                f.places.insert(id as u32, Place { piece: Some(f.pieces.len()), at: first.saturating_add(at as usize) });
            }
            f.pieces.push(data);
        }
        Some(f)
    }

    fn reader(&self, id: u32) -> Option<Reader<'_>> {
        let p = self.places.get(&id)?;
        let b = p.piece.map_or(self.b, |i| &self.pieces[i]);
        (p.at < b.len()).then_some(Reader { b, at: p.at })
    }

    /// What a reference stands for.
    fn real(&self, o: Option<&Obj>) -> Option<Obj> {
        let mut o = o?.clone();
        for _ in 0..8 {
            let Obj::Ref(id) = o else { return Some(o) };
            o = self.reader(id)?.next(true, 0)?;
        }
        None
    }

    fn dict(&self, o: Option<&Obj>) -> Option<Dict> {
        if let Obj::Dict(d) = self.real(o)? { Some(d) } else { None }
    }

    fn number(&self, o: Option<&Obj>) -> Option<f32> {
        self.real(o)?.number()
    }

    fn list(&self, o: Option<&Obj>) -> Option<Vec<Obj>> {
        if let Obj::List(v) = self.real(o)? { Some(v) } else { None }
    }

    fn stream(&self, id: u32) -> Option<(Dict, Vec<u8>)> {
        let mut r = self.reader(id)?;
        let Obj::Dict(d) = r.next(true, 0)? else { return None };
        r.skip();
        if !r.b[r.at..].starts_with(b"stream") {
            return None;
        }
        let mut from = r.at + 6;
        from += (r.b.get(from) == Some(&b'\r')) as usize;
        from += (r.b.get(from) == Some(&b'\n')) as usize;
        let ends = |e: usize| r.b.get(e..).is_some_and(|b| b[..b.len().min(12)].windows(3).any(|w| w == b"end"));
        let end = self.number(d.get("Length")).and_then(|n| from.checked_add(n as usize)).filter(|e| ends(*e)).or_else(|| find(r.b, b"endstream", from))?;
        let mut data = r.b.get(from..end)?.to_vec();
        let filters = match self.real(d.get("Filter")) {
            Some(Obj::List(v)) => v.iter().filter_map(|o| self.real(Some(o))).collect(),
            Some(o) => vec![o],
            None => Vec::new(),
        };
        for f in filters {
            data = match f.name()? {
                "FlateDecode" | "Fl" => zlib(&data, LARGEST)?,
                "ASCIIHexDecode" | "AHx" => hex(data.split(|c| *c == b'>').next()?),
                "ASCII85Decode" | "A85" => ascii85(&data)?,
                _ => return None,
            };
        }
        Some((d, data))
    }
}

fn ascii85(b: &[u8]) -> Option<Vec<u8>> {
    let b = b.strip_prefix(b"<~").unwrap_or(b);
    let (mut out, mut part) = (Vec::new(), Vec::new());
    for c in b.iter().copied().filter(|c| !is_space(*c)) {
        match c {
            b'~' => break,
            b'z' if part.is_empty() => out.extend([0; 4]),
            b'!'..=b'u' => part.push((c - b'!') as u32),
            _ => return None,
        }
        if part.len() == 5 {
            out.extend(part.drain(..).fold(0u32, |n, d| n.wrapping_mul(85).wrapping_add(d)).to_be_bytes());
        }
    }
    if part.len() > 1 {
        let n = part.len() - 1;
        part.resize(5, 84);
        out.extend(&part.iter().fold(0u32, |n, d| n.wrapping_mul(85).wrapping_add(*d)).to_be_bytes()[..n]);
    }
    Some(out)
}

// ---- fonts -------------------------------------------------------------------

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
            && let Some((_, map)) = f.stream(*id) {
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
        let mut r = Reader { b, at: 0 };
        let mut had: Vec<Obj> = Vec::new();
        let code = |b: &[u8]| b.iter().take(4).fold(0u32, |n, c| n << 8 | *c as u32);
        let said = |b: &[u8]| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>());
        while let Some(o) = r.next(false, 0) {
            let Obj::Word(w) = &o else {
                had.push(o);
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
                c @ 0x80..=0x9f => put(['€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ'][c as usize - 0x80], out),
                c => put(c as char, out),
            }
        }
    }
}

fn put(c: char, out: &mut String) {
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
fn named(n: &str) -> String {
    let n = n.split('.').next().unwrap_or("");
    if n.contains('_') {
        return n.split('_').map(named).collect();
    }
    let code = n.strip_prefix("uni").or_else(|| n.strip_prefix('u')).filter(|h| h.len() >= 4).and_then(|h| u32::from_str_radix(h.get(..h.len().min(6))?, 16).ok()).and_then(char::from_u32);
    if let Some(c) = code {
        return c.into();
    }
    const NAMES: &[(&str, &str)] = &[
        ("space", " "), ("period", "."), ("comma", ","), ("hyphen", "-"), ("endash", "–"), ("emdash", "—"), ("minus", "-"), ("colon", ":"), ("semicolon", ";"),
        ("zero", "0"), ("one", "1"), ("two", "2"), ("three", "3"), ("four", "4"), ("five", "5"), ("six", "6"), ("seven", "7"), ("eight", "8"), ("nine", "9"),
        ("parenleft", "("), ("parenright", ")"), ("bracketleft", "["), ("bracketright", "]"), ("braceleft", "{"), ("braceright", "}"), ("slash", "/"), ("backslash", "\\"),
        ("quoteright", "’"), ("quoteleft", "‘"), ("quotedblleft", "“"), ("quotedblright", "”"), ("quotesingle", "'"), ("quotedbl", "\""), ("exclam", "!"), ("question", "?"),
        ("at", "@"), ("numbersign", "#"), ("dollar", "$"), ("percent", "%"), ("ampersand", "&"), ("asterisk", "*"), ("plus", "+"), ("equal", "="), ("less", "<"), ("greater", ">"),
        ("underscore", "_"), ("bar", "|"), ("asciitilde", "~"), ("asciicircum", "^"), ("bullet", "•"), ("ellipsis", "…"), ("degree", "°"), ("section", "§"), ("Euro", "€"), ("sterling", "£"),
        ("germandbls", "ß"), ("ae", "æ"), ("AE", "Æ"), ("oe", "œ"), ("OE", "Œ"), ("dotlessi", "ı"), ("ff", "ff"), ("fi", "fi"), ("fl", "fl"), ("ffi", "ffi"), ("ffl", "ffl"),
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
        // A letter whose accent is not known is better than none.
        (Some(l), rest) => ACCENTS.iter().find(|a| a.0 == rest).map_or_else(String::new, |a| a.2.chars().position(|b| b == l).and_then(|i| a.1.chars().nth(i)).unwrap_or(l).into()),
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
            _ => return,
        };
        let mut all = Vec::new();
        for o in ids {
            if let Obj::Ref(id) = o
                && let Some((_, data)) = self.f.stream(id) {
                    all.extend(data);
                    all.push(b'\n');
                }
            if all.len() > LARGEST {
                break;
            }
        }
        let with = self.f.dict(own).unwrap_or_default();
        self.end = None;
        self.run(&all, &with, SAME, 0);
        self.close();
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
        let mut r = Reader { b, at: 0 };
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
                    if w != "T*" && let Some(Obj::Text(t)) = had.last() {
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
                        && self.f.reader(id).and_then(|mut r| r.next(true, 0)).is_some_and(|o| matches!(&o, Obj::Dict(d) if d.get("Subtype").and_then(Obj::name) == Some("Form")))
                        && let Some((d, data)) = self.f.stream(id) {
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
struct Spot {
    from: f32,
    to: f32,
    high: f32,
    at: usize,
    end: usize,
}

/// Hebrew, Arabic and Persian letters. Their numbers go the other way.
fn leftward(c: char) -> bool {
    matches!(c as u32, 0x590..=0x65f | 0x66a..=0x6ef | 0x6fa..=0x77f | 0xfb1d..=0xfdff | 0xfe70..=0xfefc)
}

/// A line that is read from right to left, as it is read. On the page its
/// letters may come in any order, so it goes by where they are.
fn turned(line: &str, spots: &mut Vec<Spot>, out: &mut String) {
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
fn alone(c: char) -> Option<char> {
    const LETTERS: &str = "ءآأؤإئابةتثجحخدذرزسشصضطظعغفقكلمنهوىي";
    Some(match c as u32 {
        0xfe80..=0xfef4 => {
            let mut at = 0xfe80;
            LETTERS.chars().find(|l| {
                at += if *l == 'ء' { 1 } else if "آأؤإاةدذرزوى".contains(*l) { 2 } else { 4 };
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
    if !b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return None;
    }
    let f = File::open(b, over)?;
    // Each time it was changed, these were written again at the end.
    let (mut root, mut i) = (None, 0);
    while let Some(at) = find(b, b"/Root", i) {
        i = at + 5;
        if let Some(r @ Obj::Ref(_)) = (Reader { b, at: i }).next(true, 0) {
            root = Some(r);
        }
    }
    if find(b, b"/Encrypt", 0).is_some_and(|i| matches!((Reader { b, at: i + 8 }).next(true, 0), Some(Obj::Ref(_) | Obj::Dict(_)))) {
        return None;
    }
    let pages = f.dict(root.as_ref())?.get("Pages")?.clone();
    let mut p = Pages { f: &f, fonts: HashMap::new(), out: String::new(), most, line: String::new(), spots: Vec::new(), end: None, steps: 5_000_000, over };
    p.tree(&pages, None, 0, &mut 20_000);
    p.close();
    Some(p.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(s: &str) -> String {
        format!("<</Length {}>> stream\n{s}\nendstream", s.len())
    }

    fn file(objects: &[(u32, String)]) -> Vec<u8> {
        let mut t = String::from("%PDF-1.7\n");
        for (id, o) in objects {
            t += &format!("{id} 0 obj\n{o}\nendobj\n");
        }
        (t + "trailer <</Root 1 0 R>>\n%%EOF").into_bytes()
    }

    fn page(content: &str) -> Vec<(u32, String)> {
        vec![
            (1, "<</Type/Catalog/Pages 2 0 R>>".into()),
            (2, "<</Kids[3 0 R]/Count 1/Resources<</Font<</F1 5 0 R/F2 6 0 R>>/XObject<</X 9 0 R>>>>>>".into()),
            (3, "<</Type/Page/Parent 2 0 R/Contents[4 0 R]>>".into()),
            (4, stream(content)),
            (5, "<</Type/Font/Subtype/Type1/FirstChar 0/Widths 8 0 R/Encoding<</Differences[1/fi/eacute/uni0416/f_f]>>>>".into()),
            (6, "<</Subtype/Type0/DescendantFonts[<</DW 500/W[1[600 600]5 7 300]>>]/ToUnicode 7 0 R>>".into()),
            (7, stream("2 beginbfchar <0001> <0048> <0002> <00690021> endbfchar 1 beginbfrange <0005> <0007> <0061> endbfrange")),
            (8, format!("[{}]", "500 ".repeat(256))),
            (9, "<</Subtype/Form/Length 24>> stream\nBT /F1 10 Tf (inner) Tj ET\nendstream".into()),
        ]
    }

    fn said(content: &str) -> String {
        text(&file(&page(content)), 10_000, &|| false).unwrap()
    }

    #[test]
    fn words_and_lines_are_seen_from_where_letters_go() {
        assert_eq!(said("BT /F1 10 Tf 50 700 Td (Hello) Tj 0 -12 Td (wor) Tj 15 0 Td (ld) Tj 20 0 Td (again) Tj ET"), "Hello\nworld again\n");
        assert_eq!(said("BT /F1 10 Tf [(Ke) 20 (rn) -300 (ed)] TJ T* 12 TL (a\\(b\\)\\101) ' ET"), "Kern ed\na(b)A\n");
        assert_eq!(said("q 2 0 0 2 0 0 cm BT /F1 1 Tf 10 0 0 10 5 5 Tm (big) Tj ET Q BT /F1 20 Tf 40 10 Td (ger) Tj ET /X Do"), "bigger\ninner\n");
        assert_eq!(said("BT /F1 10 Tf (\\001n caf\\002 \\003 \\004) Tj ET"), "fin café Ж ff\n");
        assert_eq!(said("BT /F2 10 Tf <00010002000500060007> Tj ET BI /W 1 ID (((( EI BT /F1 9 Tf 0 -30 Td (on) Tj ET"), "Hi!abc\non\n");
    }

    #[test]
    fn lines_from_right_to_left_are_turned() {
        // Each with a place, as the letters may come in any order.
        let line = |v: &[(f32, &str)]| {
            let (mut line, mut spots, mut out) = (String::new(), Vec::new(), String::new());
            for (x, t) in v {
                for (i, c) in t.chars().enumerate() {
                    let at = line.len();
                    line.push(c);
                    spots.push(Spot { from: x + i as f32 * 5.0, to: x + i as f32 * 5.0 + 5.0, high: 10.0, at, end: line.len() });
                }
            }
            turned(&line, &mut spots, &mut out);
            out
        };
        assert_eq!(line(&[(0.0, "مالس")]), "سلام");
        assert_eq!(line(&[(50.0, "نم"), (30.0, "هب"), (0.0, "1405")]), "من به 1405");
        assert_eq!(line(&[(0.0, "ات Open Source 2.5 زا")]), "از Open Source 2.5 تا");
        assert_eq!(line(&[(0.0, "ات 12 34 (زا)")]), "(از) 34 12 تا");
        let mut s = String::new();
        "ﺳﻼم ﭘﮋﮔﯽﻙ ﻱ".chars().for_each(|c| put(c, &mut s));
        assert_eq!(s, "سلام پژگیک ی");
        assert_eq!([0xfe80u32, 0xfe8e, 0xfeb6, 0xfef2, 0xfef4].map(|c| alone(char::from_u32(c).unwrap()).unwrap()), ['ء', 'ا', 'ش', 'ي', 'ي']);
    }

    #[test]
    fn packed_ones_are_read_too() {
        let z = |s: &str| sys::inflate::deflate(s.as_bytes());
        let inner = ["<</Type/Catalog/Pages 2 0 R>>", "<</Kids[3 0 R]>>", "<</Contents 4 0 R/Resources<</Font<</F 11 0 R>>>>>>", "<</Subtype/TrueType>>"];
        let (mut head, mut body) = (String::new(), String::new());
        for (id, o) in [1, 2, 3, 11].iter().zip(inner) {
            head += &format!("{id} {} ", body.len());
            body += o;
            body.push(' ');
        }
        let mut b = b"%PDF-1.5\n".to_vec();
        for (id, more, data) in [(4, String::new(), z("BT /F 9 Tf (packed words) Tj ET")), (10, format!("/Type/ObjStm/N 4/First {}", head.len()), z(&(head.clone() + &body)))] {
            b.extend(format!("{id} 0 obj <</Filter/FlateDecode{more}/Length {}>>stream\r\n", data.len()).bytes());
            b.extend(data);
            b.extend(b"\nendstream endobj\n");
        }
        b.extend(b"12 0 obj <</Type/XRef/Root 1 0 R>> endobj");
        assert_eq!(text(&b, 1000, &|| false).as_deref(), Some("packed words\n"));
        b.extend(b" trailer <</Encrypt 9 0 R>>");
        assert_eq!(text(&b, 1000, &|| false), None);
        assert_eq!(ascii85(b"<~87cURD]i,\"Ebo7~>").unwrap(), b"Hello World"[..].to_vec());
    }

    #[test]
    fn broken_ones_do_no_harm() {
        let whole = file(&page("BT /F1 10 Tf 50 700 Td (Hello) Tj [(a) -900 (b)] TJ /X Do ET BI ID x EI"));
        let mut n = 3u32;
        let mut next = |most: usize| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (n >> 8) as usize % most
        };
        for i in 0..3000 {
            let mut b = whole.clone();
            for _ in 0..1 + i % 6 {
                let at = next(b.len());
                b[at] = b"<>[]()/0 9R%\xff"[next(13)];
            }
            text(&b, 10_000, &|| false);
            text(&whole[..i % whole.len()], 10_000, &|| false);
        }
        text(&[b"%PDF-1 1 0 obj".to_vec(), b"[<<".repeat(50_000)].concat(), 1000, &|| false);
        // One that goes round in circles.
        let round = file(&[(1, "<</Pages 2 0 R>>".into()), (2, "<</Kids[2 0 R 2 0 R]>>".into()), (3, "3 0 R".into())]);
        assert_eq!(text(&round, 1000, &|| false).as_deref(), Some(""));
    }
}

#[cfg(test)]
mod compare {
    /// `ZEPH_PDF=a.pdf:b.pdf`: what is read of these, next to each as `.zeph`.
    #[test]
    #[ignore]
    fn read_these() {
        for (i, p) in std::env::var("ZEPH_PDF").unwrap().split(':').enumerate() {
            let b = std::fs::read(p).unwrap();
            let t = std::time::Instant::now();
            let s = super::text(&b, 1 << 20, &|| false);
            println!("{i}: {} KB in {:?}: {:?} letters", b.len() / 1024, t.elapsed(), s.as_ref().map(String::len));
            std::fs::write(format!("{}/{i}.zeph", std::env::var("ZEPH_OUT").unwrap()), s.unwrap_or_default()).unwrap();
        }
    }
}
