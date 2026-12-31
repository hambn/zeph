//! The ways data is packed in a PDF, except those that are only for pictures.

use super::read::{Dict, Obj, hex, is_space};
use std::borrow::Cow;
use sys::inflate;

/// One way in which something is packed, and what there is to know for it.
#[derive(Clone, Debug)]
pub struct Filter {
    pub name: String,
    pub with: Dict,
}

impl Filter {
    fn number(&self, key: &str, usual: usize) -> usize {
        self.with.get(key).and_then(Obj::whole).map_or(usual, |n| n as usize)
    }

    /// Whether it is one that makes a picture.
    fn drawn(&self) -> bool {
        !matches!(
            self.name.as_str(),
            "FlateDecode" | "Fl" | "LZWDecode" | "LZW" | "RunLengthDecode" | "RL" | "ASCIIHexDecode" | "AHx" | "ASCII85Decode" | "A85" | "Crypt"
        )
    }
}

/// Takes pieces, for as long as it wants more.
type To<'a> = &'a mut dyn FnMut(&[u8]) -> bool;

/// Unpack it up to a filter that makes a picture, and tell which one that is.
/// What is there of something broken is better than nothing.
pub fn unpack<'a, 'f>(mut data: Cow<'a, [u8]>, filters: &'f [Filter], most: usize) -> (Cow<'a, [u8]>, Option<&'f Filter>) {
    for f in filters {
        if f.drawn() {
            return (data, Some(f));
        }
        let mut out = Vec::new();
        let whole = match f.name.as_str() {
            "FlateDecode" | "Fl" if f.number("Predictor", 1) < 2 => inflate::zlib(&data, most),
            _ => None,
        };
        match whole {
            Some(v) => out = v,
            None => {
                one(&data, f, &mut |b| {
                    out.extend_from_slice(&b[..b.len().min(most - out.len())]);
                    out.len() < most
                });
            }
        }
        data = Cow::Owned(out);
    }
    (data, None)
}

/// The same in pieces, so that it is never there as a whole. Only for data
/// without a filter that makes a picture.
pub fn pour(data: &[u8], filters: &[Filter], most: usize, to: To) {
    let Some((last, before)) = filters.split_last() else {
        to(data);
        return;
    };
    one(&unpack(Cow::Borrowed(data), before, most).0, last, to);
}

fn one(d: &[u8], f: &Filter, to: To) {
    let kind = f.number("Predictor", 1);
    if kind > 1 && !f.name.starts_with('A') {
        let (parts, bits) = (f.number("Colors", 1).clamp(1, 32), f.number("BitsPerComponent", 8).clamp(1, 16));
        let long = (parts * bits * f.number("Columns", 1).clamp(1, 1 << 20)).div_ceil(8).min(1 << 22);
        let mut l = Lines { kind, parts, bits, step: (parts * bits).div_ceil(8), line: Vec::with_capacity(long + 1), above: vec![0; long] };
        plain(d, f, &mut |b| l.take(b, to));
        // The last one may have broken off.
        if l.line.len() > 1 {
            l.line.resize(long + (kind > 9) as usize, 0);
            l.done(to);
        }
        return;
    }
    plain(d, f, to);
}

fn plain(d: &[u8], f: &Filter, to: To) {
    match f.name.as_str() {
        "FlateDecode" | "Fl" => {
            let mut rest = Some(d);
            inflate::flow(
                &mut |b| {
                    b.clear();
                    b.extend_from_slice(rest.take().unwrap_or(&[]));
                    !b.is_empty()
                },
                to,
            );
        }
        "LZWDecode" | "LZW" => lzw(d, f.number("EarlyChange", 1) != 0, to),
        "RunLengthDecode" | "RL" => {
            let (mut i, mut out) = (0, Vec::with_capacity(1 << 13));
            while let Some(n) = d.get(i).map(|n| *n as usize).filter(|n| *n != 128) {
                if n < 128 {
                    out.extend_from_slice(d.get(i + 1..i + 2 + n).unwrap_or(&[]));
                    i += n + 2;
                } else {
                    out.extend(std::iter::repeat_n(d.get(i + 1).copied().unwrap_or(0), 257 - n));
                    i += 2;
                }
                if out.len() > 1 << 12 {
                    if !to(&out) {
                        return;
                    }
                    out.clear();
                }
            }
            to(&out);
        }
        "ASCIIHexDecode" | "AHx" => {
            to(&hex(d.split(|c| *c == b'>').next().unwrap_or(&[])));
        }
        "ASCII85Decode" | "A85" => {
            to(&ascii85(d));
        }
        _ => {
            to(d);
        }
    }
}

pub(super) fn ascii85(b: &[u8]) -> Vec<u8> {
    let b = b.strip_prefix(b"<~").unwrap_or(b);
    let mut out = Vec::with_capacity(b.len() / 5 * 4 + 4);
    let (mut part, mut n) = (0u32, 0);
    for c in b.iter().copied().filter(|c| !is_space(*c)) {
        // A single letter may stand for four.
        if out.len() > 64 << 20 {
            break;
        }
        match c {
            b'z' if n == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                part = part.wrapping_mul(85).wrapping_add((c - b'!') as u32);
                n += 1;
                if n == 5 {
                    out.extend(part.to_be_bytes());
                    (part, n) = (0, 0);
                }
            }
            _ => break,
        }
    }
    if n > 1 {
        part = (n..5).fold(part, |p, _| p.wrapping_mul(85).wrapping_add(84));
        out.extend(&part.to_be_bytes()[..n - 1]);
    }
    out
}

/// Codes stand for strings that were there before. `early`: they grow longer
/// one sooner than they need to.
fn lzw(d: &[u8], early: bool, to: To) {
    // Each string is another one and a letter; `long` is how many it has.
    let (mut before, mut letter, mut long) = (vec![0u16; 4097], vec![0u8; 4097], vec![1u16; 4097]);
    (0..256).for_each(|i| letter[i] = i as u8);
    let (mut next, mut bits, mut hold, mut n) = (258usize, 9u32, 0u32, 0u32);
    let mut last: Option<usize> = None;
    let mut out: Vec<u8> = Vec::with_capacity(1 << 13);
    for b in d {
        hold = hold << 8 | *b as u32;
        n += 8;
        if n < bits {
            continue;
        }
        n -= bits;
        let code = (hold >> n) as usize & ((1 << bits) - 1);
        match code {
            256 => {
                (next, bits, last) = (258, 9, None);
                continue;
            }
            257 => break,
            _ => {}
        }
        if code > next || (code == next && last.is_none()) {
            break;
        }
        let at = out.len();
        let whole = if code < next { code } else { last.unwrap_or(0) };
        let len = long[whole] as usize;
        out.resize(at + len, 0);
        let mut c = whole;
        for o in out[at..].iter_mut().rev() {
            *o = letter[c];
            c = before[c] as usize;
        }
        let first = out[at];
        if code == next {
            out.push(first);
        }
        if let Some(l) = last
            && next < 4096
        {
            (before[next], letter[next], long[next]) = (l as u16, first, long[l].saturating_add(1));
            next += 1;
        }
        bits = match next + early as usize {
            ..512 => 9,
            512..1024 => 10,
            1024..2048 => 11,
            _ => 12,
        };
        last = Some(code);
        if out.len() > 1 << 12 {
            if !to(&out) {
                return;
            }
            out.clear();
        }
    }
    to(&out);
}

/// Lines that were written as what differs from their neighbours, which packs
/// better.
struct Lines {
    kind: usize,
    parts: usize,
    bits: usize,
    /// How far back the pixel to the left is.
    step: usize,
    line: Vec<u8>,
    above: Vec<u8>,
}

impl Lines {
    fn take(&mut self, mut d: &[u8], to: To) -> bool {
        let long = self.above.len() + (self.kind > 9) as usize;
        while !d.is_empty() {
            let n = (long - self.line.len()).min(d.len());
            self.line.extend_from_slice(&d[..n]);
            d = &d[n..];
            if self.line.len() == long && !self.done(to) {
                return false;
            }
        }
        true
    }

    fn done(&mut self, to: To) -> bool {
        let n = self.step;
        if self.kind > 9 {
            let how = self.line.remove(0);
            let (l, up) = (&mut self.line, &self.above);
            for i in 0..l.len() {
                let (left, corner) = if i >= n { (l[i - n], up[i - n]) } else { (0, 0) };
                l[i] = l[i].wrapping_add(match how {
                    1 => left,
                    2 => up[i],
                    3 => ((left as u16 + up[i] as u16) / 2) as u8,
                    4 => {
                        let (a, b, c) = (left as i16, up[i] as i16, corner as i16);
                        let (x, y, z) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                        if x <= y && x <= z {
                            left
                        } else if y <= z {
                            up[i]
                        } else {
                            corner
                        }
                    }
                    _ => 0,
                });
            }
        } else if self.bits == 8 {
            (n..self.line.len()).for_each(|i| self.line[i] = self.line[i].wrapping_add(self.line[i - n]));
        } else if self.bits == 16 {
            for i in (n..self.line.len() - 1).step_by(2) {
                let at = |l: &[u8], i: usize| u16::from_be_bytes([l[i], l[i + 1]]);
                let v = at(&self.line, i).wrapping_add(at(&self.line, i - n));
                self.line[i..i + 2].copy_from_slice(&v.to_be_bytes());
            }
        } else {
            let (bits, all) = (self.bits, self.line.len() * 8 / self.bits);
            let mask = (1u8 << bits) - 1;
            let by = |i: usize| 8 - bits - i * bits % 8;
            for i in self.parts..all {
                let at = |l: &[u8], i: usize| l[i * bits / 8] >> by(i) & mask;
                let v = at(&self.line, i).wrapping_add(at(&self.line, i - self.parts)) & mask;
                let b = &mut self.line[i * bits / 8];
                *b = *b & !(mask << by(i)) | v << by(i);
            }
        }
        let more = to(&self.line);
        std::mem::swap(&mut self.line, &mut self.above);
        self.line.clear();
        more
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(name: &str, with: &[(&str, f64)]) -> Filter {
        Filter { name: name.into(), with: Dict(with.iter().map(|(k, v)| (k.to_string(), Obj::Number(*v))).collect()) }
    }

    fn all(d: &[u8], f: &[Filter]) -> Vec<u8> {
        let mut v = Vec::new();
        pour(d, f, 1 << 20, &mut |b| {
            v.extend_from_slice(b);
            true
        });
        assert_eq!(v, unpack(Cow::Borrowed(d), f, 1 << 20).0.into_owned());
        v
    }

    #[test]
    fn each_way_is_undone() {
        // The example of the standard.
        assert_eq!(all(&[0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01], &[filter("LZWDecode", &[])]), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        assert_eq!(all(&[2, 1, 2, 3, 254, 9, 128, 7], &[filter("RL", &[])]), [1, 2, 3, 9, 9, 9]);
        assert_eq!(all(b"<~87cURD]i,\"Ebo7~>", &[filter("A85", &[])]), b"Hello World");
        let z = inflate::deflate(&[2, 1, 2, 3, 2, 1, 1, 1, 1, 5, 1, 1, 4, 1, 1, 1]);
        assert_eq!(all(&z, &[filter("Fl", &[("Predictor", 15.0), ("Columns", 3.0)])]), [1, 2, 3, 2, 3, 4, 5, 6, 7, 6, 7, 8]);
        let z = inflate::deflate(&[1, 1, 1, 0x11, 0x11, 0x11]);
        assert_eq!(all(&z, &[filter("Fl", &[("Predictor", 2.0), ("Columns", 3.0)])]), [1, 2, 3, 0x11, 0x22, 0x33]);
        assert_eq!(all(&inflate::deflate(&[0x11, 0x11]), &[filter("Fl", &[("Predictor", 2.0), ("Columns", 4.0), ("BitsPerComponent", 4.0)])]), [0x12, 0x34]);
    }
}
