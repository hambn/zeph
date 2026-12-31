//! What a PDF is written in: numbers, names, texts, and lists of them.

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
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
pub struct Dict(pub Vec<(String, Obj)>);

impl Dict {
    pub fn get(&self, key: &str) -> Option<&Obj> {
        self.0.iter().find(|e| e.0 == key).map(|e| &e.1)
    }
}

impl Obj {
    pub fn number(&self) -> Option<f32> {
        if let Obj::Number(n) = self { Some(*n as f32) } else { None }
    }
    pub fn whole(&self) -> Option<u64> {
        if let Obj::Number(n) = self { (*n >= 0.0).then_some(*n as u64) } else { None }
    }
    pub fn name(&self) -> Option<&str> {
        if let Obj::Name(n) = self { Some(n) } else { None }
    }
    pub fn list(&self) -> &[Obj] {
        if let Obj::List(v) = self { v } else { &[] }
    }
}

pub struct Reader<'a> {
    pub b: &'a [u8],
    pub at: usize,
    /// How many more things the one that is read now may have in it.
    left: usize,
}

/// The most things in one list, with all lists in it.
const MOST: usize = 1 << 20;
/// The longest name.
const LONGEST: usize = 4096;

pub fn is_space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_mark(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        Reader::at(b, 0)
    }

    pub fn at(b: &'a [u8], at: usize) -> Reader<'a> {
        Reader { b, at, left: MOST }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    pub fn skip(&mut self) {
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
        &self.b[from..self.at.min(from + LONGEST)]
    }

    /// The next thing. In what a page does, two numbers and an R are no reference.
    pub fn next(&mut self, refs: bool, deep: usize) -> Option<Obj> {
        self.left = if deep == 0 { MOST } else { self.left.checked_sub(1)? };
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
                if refs
                    && whole
                    && let Some(id) = self.reference(w)
                {
                    return Some(Obj::Ref(id));
                }
                Some(Obj::Number(n))
            }
        }
    }

    /// "12 0 R", with the first number just read.
    fn reference(&mut self, first: &[u8]) -> Option<u32> {
        let id = std::str::from_utf8(first).ok()?.parse().ok()?;
        let mut r = Reader::at(self.b, self.at);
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

pub fn hex(b: &[u8]) -> Vec<u8> {
    let d: Vec<u8> = b.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
    d.chunks(2).map(|c| c[0] << 4 | c.get(1).unwrap_or(&0)).collect()
}
