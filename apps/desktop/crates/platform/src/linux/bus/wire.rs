//! Values as bytes, and back.

use super::value::V;

pub(super) struct Reader<'a> {
    d: &'a [u8],
    at: usize,
    depth: u32,
}

impl<'a> Reader<'a> {
    /// Reads `d` from byte `at` on: the sizes of things depend on where they are.
    pub(super) fn new(d: &'a [u8], at: usize) -> Self {
        Reader { d, at, depth: 0 }
    }

    fn skip(&mut self, n: usize) {
        self.at = self.at.next_multiple_of(n);
    }

    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let r = self.d.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(r)
    }

    fn u32(&mut self) -> Option<u32> {
        self.skip(4);
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        self.skip(8);
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn text(&mut self, n: usize) -> Option<String> {
        let t = String::from_utf8_lossy(self.take(n)?).into_owned();
        self.at += 1;
        Some(t)
    }

    pub(super) fn all(&mut self, mut sig: &[u8]) -> Option<Vec<V>> {
        let mut v = Vec::new();
        while !sig.is_empty() {
            let n = one(sig)?;
            v.push(self.value(sig.get(..n)?)?);
            sig = &sig[n..];
        }
        Some(v)
    }

    pub(super) fn value(&mut self, sig: &[u8]) -> Option<V> {
        self.depth += 1;
        if self.depth > 60 {
            return None;
        }
        let v = match sig[0] {
            b'y' => V::Byte(self.take(1)?[0]),
            b'b' => V::Bool(self.u32()? != 0),
            c @ (b'n' | b'q') => {
                self.skip(2);
                let n = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
                if c == b'n' { V::I16(n as i16) } else { V::U16(n) }
            }
            b'i' => V::I32(self.u32()? as i32),
            b'u' => V::U32(self.u32()?),
            b'h' => V::Fd(self.u32()?),
            b'x' => V::I64(self.u64()? as i64),
            b't' => V::U64(self.u64()?),
            b'd' => V::F64(f64::from_bits(self.u64()?)),
            c @ (b's' | b'o') => {
                let n = self.u32()? as usize;
                let t = self.text(n)?;
                if c == b's' { V::Str(t) } else { V::Path(t) }
            }
            b'g' => {
                let n = self.take(1)?[0] as usize;
                V::Sig(self.text(n)?)
            }
            b'v' => {
                let n = self.take(1)?[0] as usize;
                let t = self.text(n)?;
                if one(t.as_bytes())? != t.len() {
                    return None;
                }
                V::Var(Box::new(self.value(t.as_bytes())?))
            }
            b'a' => {
                let n = self.u32()? as usize;
                self.skip(align(*sig.get(1)?));
                let end = self.at.checked_add(n).filter(|e| *e <= self.d.len())?;
                let mut v = Vec::new();
                while self.at < end {
                    v.push(self.value(&sig[1..])?);
                }
                V::Arr(String::from_utf8_lossy(&sig[1..]).into_owned(), v)
            }
            b'(' => {
                self.skip(8);
                V::Struct(self.all(&sig[1..sig.len() - 1])?)
            }
            b'{' => {
                self.skip(8);
                let mut v = self.all(&sig[1..sig.len() - 1])?.into_iter();
                V::Entry(Box::new(v.next()?), Box::new(v.next()?))
            }
            _ => return None,
        };
        self.depth -= 1;
        Some(v)
    }
}

pub(super) fn pad(o: &mut Vec<u8>, n: usize) {
    while o.len() % n != 0 {
        o.push(0);
    }
}

fn align(sig: u8) -> usize {
    match sig {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 4,
    }
}

pub(super) fn put(o: &mut Vec<u8>, v: &V) {
    match v {
        V::Byte(b) => o.push(*b),
        V::Bool(b) => put(o, &V::U32(*b as u32)),
        V::I16(n) => put(o, &V::U16(*n as u16)),
        V::U16(n) => {
            pad(o, 2);
            o.extend(n.to_le_bytes());
        }
        V::I32(n) => put(o, &V::U32(*n as u32)),
        V::U32(n) | V::Fd(n) => {
            pad(o, 4);
            o.extend(n.to_le_bytes());
        }
        V::I64(n) => put(o, &V::U64(*n as u64)),
        V::F64(n) => put(o, &V::U64(n.to_bits())),
        V::U64(n) => {
            pad(o, 8);
            o.extend(n.to_le_bytes());
        }
        V::Str(t) | V::Path(t) => {
            put(o, &V::U32(t.len() as u32));
            o.extend(t.as_bytes());
            o.push(0);
        }
        V::Sig(t) => {
            o.push(t.len() as u8);
            o.extend(t.as_bytes());
            o.push(0);
        }
        V::Arr(e, v) => {
            pad(o, 4);
            let at = o.len();
            o.extend([0; 4]);
            pad(o, align(e.as_bytes()[0]));
            let start = o.len();
            for x in v {
                put(o, x);
            }
            let n = (o.len() - start) as u32;
            o[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        V::Struct(v) => {
            pad(o, 8);
            v.iter().for_each(|x| put(o, x));
        }
        V::Entry(k, v) => {
            pad(o, 8);
            put(o, k);
            put(o, v);
        }
        V::Var(v) => {
            put(o, &V::Sig(v.sig()));
            put(o, v);
        }
    }
}

/// The end of the first complete type in a signature.
fn one(sig: &[u8]) -> Option<usize> {
    match sig.first()? {
        b'a' => Some(1 + one(&sig[1..])?),
        o @ (b'(' | b'{') => {
            let close = if *o == b'(' { b')' } else { b'}' };
            let mut i = 1;
            while *sig.get(i)? != close {
                i += one(&sig[i..])?;
            }
            Some(i + 1)
        }
        _ => Some(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::bus::{options, s};

    #[test]
    fn writes_what_it_reads() {
        let v = vec![
            V::Byte(7),
            s("hi"),
            options(vec![("a", V::U32(5)), ("b", V::Arr("s".into(), vec![s("x"), s("yy")]))]),
            V::Arr("(uubbbs)".into(), vec![]),
            V::Struct(vec![V::I64(-4), V::Bool(true), V::F64(0.5)]),
        ];
        let sig: String = v.iter().map(V::sig).collect();
        assert_eq!(sig, "ysa{sv}a(uubbbs)(xbd)");
        let mut o = Vec::new();
        v.iter().for_each(|x| put(&mut o, x));
        assert_eq!(Reader::new(&o, 0).all(sig.as_bytes()).unwrap(), v);
        // Cut short, it fails instead of reading past the end.
        for n in 0..o.len() {
            let _ = Reader::new(&o[..n], 0).all(sig.as_bytes());
        }
    }
}
