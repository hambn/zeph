//! What a plugin says about itself, in the form Qt keeps it.

use engine::json::Json;

pub(super) struct Cbor<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Cbor<'a> {
    pub(super) fn new(b: &'a [u8], from: usize) -> Self {
        Cbor { b, i: from }
    }

    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let end = self.i.checked_add(n)?;
        let r = self.b.get(self.i..end)?;
        self.i = end;
        Some(r)
    }

    /// The kind of the next thing and its number, or none if it ends with a mark.
    fn head(&mut self) -> Option<(u8, Option<u64>)> {
        let t = self.take(1)?[0];
        let n = match t & 31 {
            n @ 0..24 => n as u64,
            n @ 24..28 => self.take(1 << (n - 24))?.iter().fold(0, |s, b| s << 8 | *b as u64),
            31 => return Some((t >> 5, None)),
            _ => return None,
        };
        Some((t >> 5, Some(n)))
    }

    fn ended(&mut self, n: Option<u64>, had: usize) -> bool {
        match n {
            Some(n) => had as u64 >= n,
            None => {
                let end = self.b.get(self.i).is_none_or(|b| *b == 0xff);
                self.i += end as usize;
                end
            }
        }
    }

    pub(super) fn value(&mut self, deep: u32) -> Option<Json> {
        if deep > 20 {
            return None;
        }
        Some(match self.head()? {
            (0, Some(n)) => Json::Num(n as f64),
            (1, Some(n)) => Json::Num(-1.0 - n as f64),
            (2 | 3, Some(n)) => Json::Str(String::from_utf8_lossy(self.take(usize::try_from(n).ok()?)?).into_owned()),
            (4, n) => {
                let mut v = Vec::new();
                while !self.ended(n, v.len()) {
                    v.push(self.value(deep + 1)?);
                }
                Json::List(v)
            }
            (5, n) => {
                let mut v = Vec::new();
                while !self.ended(n, v.len()) {
                    let k = match self.value(deep + 1)? {
                        Json::Str(s) => s,
                        Json::Num(n) => n.to_string(),
                        _ => return None,
                    };
                    v.push((k, self.value(deep + 1)?));
                }
                Json::Map(v)
            }
            (6, _) => self.value(deep + 1)?,
            (7, Some(20)) => Json::Bool(false),
            (7, Some(21)) => Json::Bool(true),
            (7, Some(_)) => Json::Null,
            _ => return None,
        })
    }
}
