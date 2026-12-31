//! Reads and writes the compression used by PNG, gzip and zlib.

/// What is packed, which may come in pieces.
struct Bits<'f, B> {
    d: B,
    i: usize,
    hold: u64,
    n: u32,
    /// Puts the next piece in the place of this one, if there is any.
    more: &'f mut dyn FnMut(&mut B) -> bool,
    /// How many bytes were read past the end, for which noughts are given.
    past: usize,
}

impl<B: AsRef<[u8]>> Bits<'_, B> {
    #[inline(always)]
    fn fill(&mut self) {
        while self.n <= 56 {
            let b = match self.d.as_ref().get(self.i) {
                Some(b) => *b,
                None => self.next_piece(),
            };
            self.i += 1;
            self.hold |= (b as u64) << self.n;
            self.n += 8;
        }
    }

    #[cold]
    fn next_piece(&mut self) -> u8 {
        while self.past == 0 && (self.more)(&mut self.d) {
            if let Some(b) = self.d.as_ref().first() {
                self.i = 0;
                return *b;
            }
        }
        self.past += 1;
        0
    }

    #[inline(always)]
    fn take(&mut self, n: u32) -> u32 {
        if self.n < n {
            self.fill();
        }
        let v = (self.hold & ((1u64 << n) - 1)) as u32;
        self.hold >>= n;
        self.n -= n;
        v
    }

    /// Go on at the next whole byte.
    fn align(&mut self) {
        let odd = self.n % 8;
        self.take(odd);
    }

    fn ended(&self) -> bool {
        self.past > 16
    }
}

/// What comes out: all of it up to a limit, or handed on in pieces with only
/// as much kept as can be asked for again.
struct Out<'f> {
    v: Vec<u8>,
    limit: usize,
    to: Option<&'f mut dyn FnMut(&[u8]) -> bool>,
    /// How much of what is kept was handed on.
    done: usize,
}

const WINDOW: usize = 32 << 10;

impl Out<'_> {
    /// Room for so many more, or `None` when it is to end.
    #[inline(always)]
    fn room(&mut self, n: usize) -> Option<()> {
        if self.v.len() + n <= self.limit { Some(()) } else { self.hand_on() }
    }

    #[cold]
    fn hand_on(&mut self) -> Option<()> {
        let to = self.to.as_mut()?;
        if !to(&self.v[self.done..]) {
            return None;
        }
        let from = self.v.len().saturating_sub(WINDOW);
        self.v.copy_within(from.., 0);
        self.v.truncate(self.v.len() - from);
        self.done = self.v.len();
        Some(())
    }
}

const FAST: u32 = 10;
/// Codes up to `FAST` bits are looked up at once, longer ones bit by bit.
struct Huffman {
    fast: Vec<u16>,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lens: &[u8]) -> Huffman {
        let mut counts = [0u16; 16];
        for &l in lens {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offs = [0u16; 16];
        for i in 1..16 {
            offs[i] = offs[i - 1] + counts[i - 1];
        }
        let mut symbols = vec![0u16; lens.len()];
        for (s, &l) in lens.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        let mut fast = vec![0u16; 1 << FAST];
        let (mut code, mut k) = (0u32, 0usize);
        for len in 1..=FAST {
            for _ in 0..counts[len as usize] {
                let mut i = code.reverse_bits() >> (32 - len);
                while i < 1 << FAST {
                    fast[i as usize] = symbols[k] << 4 | len as u16;
                    i += 1 << len;
                }
                k += 1;
                code += 1;
            }
            code <<= 1;
        }
        Huffman { fast, counts, symbols }
    }

    #[inline(always)]
    fn read<B: AsRef<[u8]>>(&self, b: &mut Bits<B>) -> Option<u32> {
        if b.n < 16 {
            b.fill();
        }
        let e = self.fast[(b.hold & ((1 << FAST) - 1)) as usize];
        if e != 0 {
            let l = (e & 15) as u32;
            b.hold >>= l;
            b.n -= l;
            return Some((e >> 4) as u32);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.take(1) as i32;
            let c = self.counts[len] as i32;
            if code - c < first {
                return self.symbols.get((index + code - first) as usize).map(|s| *s as u32);
            }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        None
    }
}

const LEN: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2),
    (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5),
    (163, 5), (195, 5), (227, 5), (258, 0),
];
const DIST: [(u16, u8); 30] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5),
    (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9), (2049, 10), (3073, 10),
    (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13),
];

/// Raw deflate data. Refuses to grow past `limit` bytes.
pub fn inflate(d: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut b = Bits { d, i: 0, hold: 0, n: 0, more: &mut |_| false, past: 0 };
    let mut out = Out { v: Vec::with_capacity((d.len() * 4).min(limit)), limit, to: None, done: 0 };
    run(&mut b, &mut out)?;
    Some(out.v)
}

/// What zlib packed, in pieces that `next` puts in the place of the last one,
/// unpacked in pieces that `to` takes for as long as it wants more. Whether it
/// came to its end.
pub fn flow(next: &mut dyn FnMut(&mut Vec<u8>) -> bool, to: &mut dyn FnMut(&[u8]) -> bool) -> bool {
    let mut b = Bits { d: Vec::new(), i: 0, hold: 0, n: 0, more: next, past: 0 };
    b.take(16);
    let mut out = Out { v: Vec::with_capacity(4 * WINDOW), limit: 4 * WINDOW, to: Some(to), done: 0 };
    let whole = run(&mut b, &mut out).is_some();
    // Also what is there of one that broke off.
    out.hand_on().is_some() && whole
}

fn run<B: AsRef<[u8]>>(b: &mut Bits<B>, out: &mut Out) -> Option<()> {
    loop {
        if b.ended() {
            return None;
        }
        let last = b.take(1);
        match b.take(2) {
            0 => {
                b.align();
                let mut len = b.take(16) as usize;
                b.take(16);
                while len > 0 && b.n > 0 {
                    out.room(1)?;
                    out.v.push(b.take(8) as u8);
                    len -= 1;
                }
                while len > 0 {
                    if b.i >= b.d.as_ref().len() {
                        let first = b.next_piece();
                        if b.past > 0 {
                            return None;
                        }
                        out.room(1)?;
                        out.v.push(first);
                        b.i = 1;
                        len -= 1;
                        continue;
                    }
                    let part = len.min(b.d.as_ref().len() - b.i).min(WINDOW);
                    out.room(part)?;
                    out.v.extend_from_slice(&b.d.as_ref()[b.i..b.i + part]);
                    b.i += part;
                    len -= part;
                }
            }
            kind @ (1 | 2) => {
                let (lit, dist) = if kind == 1 {
                    let mut l = [8u8; 288];
                    l[144..256].fill(9);
                    l[256..280].fill(7);
                    (Huffman::new(&l), Huffman::new(&[5; 30]))
                } else {
                    let (hl, hd, hc) = (b.take(5) as usize + 257, b.take(5) as usize + 1, b.take(4) as usize + 4);
                    let mut cl = [0u8; 19];
                    for &i in &[16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15][..hc] {
                        cl[i as usize] = b.take(3) as u8;
                    }
                    let h = Huffman::new(&cl);
                    let mut lens = Vec::with_capacity(hl + hd);
                    while lens.len() < hl + hd {
                        match h.read(b)? {
                            s @ 0..=15 => lens.push(s as u8),
                            16 => {
                                let p = *lens.last()?;
                                for _ in 0..3 + b.take(2) {
                                    lens.push(p);
                                }
                            }
                            17 => lens.resize(lens.len() + 3 + b.take(3) as usize, 0),
                            _ => lens.resize(lens.len() + 11 + b.take(7) as usize, 0),
                        }
                    }
                    (Huffman::new(&lens[..hl]), Huffman::new(&lens[hl..hl + hd]))
                };
                loop {
                    let s = lit.read(b)?;
                    if s < 256 {
                        out.room(1)?;
                        out.v.push(s as u8);
                    } else if s == 256 {
                        break;
                    } else {
                        let (l, e) = *LEN.get(s as usize - 257)?;
                        let len = l as usize + b.take(e as u32) as usize;
                        let (o, e) = *DIST.get(dist.read(b)? as usize)?;
                        let off = o as usize + b.take(e as u32) as usize;
                        out.room(len)?;
                        let from = out.v.len().checked_sub(off)?;
                        if off >= len {
                            out.v.extend_from_within(from..from + len);
                        } else {
                            for k in 0..len {
                                out.v.push(out.v[from + k]);
                            }
                        }
                    }
                    if b.ended() {
                        return None;
                    }
                }
            }
            _ => return None,
        }
        if last == 1 {
            // Noughts that were made up can read like an end.
            return (b.past as u32 * 8 <= b.n).then_some(());
        }
    }
}

pub fn zlib(d: &[u8], limit: usize) -> Option<Vec<u8>> {
    inflate(d.get(2..)?, limit)
}

pub fn gunzip(d: &[u8]) -> Option<Vec<u8>> {
    gunzip_limit(d, 64 << 20)
}

/// Decompress a gzip stream, refusing to grow past `limit` bytes.
pub fn gunzip_limit(d: &[u8], limit: usize) -> Option<Vec<u8>> {
    let flags = *d.get(3)?;
    let mut i = 10;
    if flags & 4 != 0 {
        i += 2 + u16::from_le_bytes([*d.get(i)?, *d.get(i + 1)?]) as usize;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            i += d.get(i..)?.iter().position(|b| *b == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        i += 2;
    }
    inflate(d.get(i..)?, limit)
}

/// Compress with a single pass of matching and the fixed codes: quick, and
/// small enough for screenshots and graphs.
pub fn deflate(d: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let (mut hold, mut n) = (0u64, 0u32);
    let mut put = |out: &mut Vec<u8>, v: u32, bits: u32| {
        hold |= (v as u64) << n;
        n += bits;
        while n >= 8 {
            out.push(hold as u8);
            hold >>= 8;
            n -= 8;
        }
    };
    let symbol = |s: u32| match s {
        0..=143 => (0x30 + s, 8),
        144..=255 => (0x190 + s - 144, 9),
        256..=279 => (s - 256, 7),
        _ => (0xc0 + s - 280, 8),
    };
    let code = |(c, l): (u32, u32)| (c.reverse_bits() >> (32 - l), l);
    put(&mut out, 0b011, 3);
    let mut seen = vec![u32::MAX; 1 << 15];
    let mut i = 0;
    while i < d.len() {
        let mut found = (0, 0);
        if i + 4 <= d.len() {
            let v = u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
            let h = (v.wrapping_mul(0x9e37_79b1) >> 17) as usize;
            let at = std::mem::replace(&mut seen[h], i as u32) as usize;
            if at != u32::MAX as usize && i - at <= 32768 {
                let len = d[i..].iter().zip(&d[at..]).take(258).take_while(|(a, b)| a == b).count();
                if len >= 4 {
                    found = (len, i - at);
                }
            }
        }
        if found.0 > 0 {
            let k = LEN.iter().rposition(|l| l.0 as usize <= found.0).unwrap();
            let (c, l) = code(symbol(257 + k as u32));
            put(&mut out, c, l);
            put(&mut out, (found.0 - LEN[k].0 as usize) as u32, LEN[k].1 as u32);
            let k = DIST.iter().rposition(|l| l.0 as usize <= found.1).unwrap();
            put(&mut out, (k as u32).reverse_bits() >> 27, 5);
            put(&mut out, (found.1 - DIST[k].0 as usize) as u32, DIST[k].1 as u32);
            i += found.0;
        } else {
            let (c, l) = code(symbol(d[i] as u32));
            put(&mut out, c, l);
            i += 1;
        }
    }
    put(&mut out, 0, 7);
    put(&mut out, 0, 7);
    let (mut a, mut b) = (1u32, 0u32);
    for c in d.chunks(5552) {
        for &v in c {
            a += v as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_in_pieces_and_goes_in_pieces() {
        let text: Vec<u8> = (0..300_000u32).flat_map(|i| (i / 7).to_le_bytes()).collect();
        fn next(from: &mut std::slice::Chunks<u8>, b: &mut Vec<u8>) -> bool {
            from.next().map(|n| *b = n.to_vec()).is_some()
        }
        // Once packed, and once only wrapped.
        let mut plain = vec![0x78, 1];
        for (i, c) in text.chunks(60_000).enumerate() {
            plain.push(((i + 1) * 60_000 >= text.len()) as u8);
            plain.extend((c.len() as u16).to_le_bytes());
            plain.extend((!c.len() as u16).to_le_bytes());
            plain.extend_from_slice(c);
        }
        for d in [deflate(&text), plain] {
            assert!(zlib(&d, text.len()).is_some_and(|t| t == text));
            assert!(zlib(&d, text.len() - 1).is_none());
            for piece in [1000, 7, d.len()] {
                let (mut out, mut from) = (Vec::new(), d.chunks(piece));
                assert!(flow(&mut |b| next(&mut from, b), &mut |b| {
                    out.extend_from_slice(b);
                    true
                }));
                assert!(out == text);
            }
            // Enough can be enough, and one that is cut off is no end.
            assert!(!flow(&mut |_| false, &mut |_| true));
            let (mut n, mut from) = (0, d.chunks(5000));
            assert!(!flow(&mut |b| next(&mut from, b), &mut |b| {
                n += b.len();
                n < 200_000
            }));
            assert!((200_000..400_000).contains(&n));
            let mut from = d[..d.len() / 2].chunks(5000);
            assert!(!flow(&mut |b| next(&mut from, b), &mut |_| true));
        }
    }
}
