//! PDFs that are locked, but open without a password: what many programs make
//! to forbid printing or changing them. One that asks for a password stays shut.

use super::read::{Dict, Obj};
use crate::{md5, sha256};

#[derive(Clone, Copy, PartialEq)]
enum How {
    Plain,
    Rc4,
    Aes,
    /// With one key for all of it.
    Whole,
}

pub struct Lock {
    key: Vec<u8>,
    data: How,
    texts: How,
    /// The object that says how it is locked, which is not.
    not: u32,
}

/// What a missing password is filled up with.
const PAD: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9,
    0xfe, 0x64, 0x53, 0x69, 0x7a,
];

impl Lock {
    /// None when it needs a password.
    pub fn open(d: &Dict, id: &[u8], not: u32) -> Option<Lock> {
        let n = |k: &str| if let Some(Obj::Number(n)) = d.get(k) { Some(*n as i64) } else { None };
        let t = |k: &str| if let Some(Obj::Text(t)) = d.get(k) { Some(&t[..]) } else { None };
        if d.get("Filter").and_then(Obj::name) != Some("Standard") {
            return None;
        }
        let (v, r) = (n("V").unwrap_or(0), n("R")?);
        let (o, u) = (t("O")?, t("U")?);
        let how = |k: &str| {
            if v < 4 {
                return How::Rc4;
            }
            let name = d.get(k).and_then(Obj::name).unwrap_or("Identity");
            let one = if let Some(Obj::Dict(c)) = d.get("CF") { c.get(name) } else { None };
            match if let Some(Obj::Dict(c)) = one { c.get("CFM").and_then(Obj::name) } else { None } {
                Some("V2") => How::Rc4,
                Some("AESV2") => How::Aes,
                Some("AESV3") => How::Whole,
                _ => How::Plain,
            }
        };
        let (data, texts) = (how("StmF"), how("StrF"));
        if (data, texts) == (How::Plain, How::Plain) {
            // Only what is attached is locked.
            return Some(Lock { key: Vec::new(), data, texts, not });
        }
        if r >= 5 {
            let (u, ue) = (u.get(..48)?, t("UE")?.get(..32)?);
            let hash = |salt: &[u8], with: &[u8]| if r == 5 { sha256::raw(&[salt, with].concat()) } else { long_hash(salt, with) };
            // For whoever reads it, and for whoever made it.
            let (salt, with, mut key) = if hash(&u[32..40], &[]) == u[..32] {
                (&u[40..48], &[][..], ue.to_vec())
            } else if o.len() >= 48 && hash(&o[32..40], u) == o[..32] {
                (&o[40..48], u, t("OE")?.get(..32)?.to_vec())
            } else {
                return None;
            };
            Aes::new(&hash(salt, with)).undo(&[0; 16], &mut key);
            return Some(Lock { key, data, texts, not });
        }
        let size = if r == 2 { 5 } else { (n("Length").unwrap_or(40) / 8).clamp(5, 16) as usize };
        // Newer ones may only say it further inside.
        let size = if v == 4 { 16 } else { size };
        let mut all = PAD.to_vec();
        all.extend(o.get(..32)?);
        all.extend((n("P")? as u32).to_le_bytes());
        all.extend(id);
        if r >= 4 && d.get("EncryptMetadata") == Some(&Obj::Word("false".into())) {
            all.extend([255; 4]);
        }
        let mut key = md5::raw(&all);
        if r >= 3 {
            (0..50).for_each(|_| key = md5::raw(&key[..size]));
        }
        let key = key[..size].to_vec();
        let right = if r == 2 {
            rc4(&key, &PAD) == u.get(..32)?
        } else {
            let mut h = md5::raw(&[&PAD[..], id].concat()).to_vec();
            for i in 0..20 {
                h = rc4(&key.iter().map(|k| k ^ i).collect::<Vec<_>>(), &h);
            }
            h == u.get(..16)?
        };
        right.then_some(Lock { key, data, texts, not })
    }

    fn undo(&self, how: How, d: &[u8], id: u32, turn: u32) -> Vec<u8> {
        let mut key = self.key.clone();
        if matches!(how, How::Rc4 | How::Aes) {
            key.extend(&id.to_le_bytes()[..3]);
            key.extend(&turn.to_le_bytes()[..2]);
            if how == How::Aes {
                key.extend(b"sAlT");
            }
            let n = (self.key.len() + 5).min(16);
            key = md5::raw(&key)[..n].to_vec();
        }
        match how {
            How::Plain => d.to_vec(),
            How::Rc4 => rc4(&key, d),
            How::Aes | How::Whole => {
                if d.len() < 32 {
                    return Vec::new();
                }
                let mut v = d[16..d.len() / 16 * 16].to_vec();
                Aes::new(&key).undo(&d[..16], &mut v);
                let more = v.last().map_or(0, |n| *n as usize);
                if (1..=16).contains(&more) {
                    v.truncate(v.len() - more);
                }
                v
            }
        }
    }

    pub fn data(&self, d: &[u8], id: u32, turn: u32) -> Vec<u8> {
        self.undo(self.data, d, id, turn)
    }

    /// Every text in an object.
    pub fn texts(&self, o: &mut Obj, id: u32, turn: u32) {
        match o {
            _ if self.texts == How::Plain || id == self.not => {}
            Obj::Text(t) => *t = self.undo(self.texts, t, id, turn),
            Obj::List(v) => v.iter_mut().for_each(|o| self.texts(o, id, turn)),
            Obj::Dict(d) => d.0.iter_mut().for_each(|v| self.texts(&mut v.1, id, turn)),
            _ => {}
        }
    }
}

fn rc4(key: &[u8], d: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    d.iter()
        .map(|b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

/// What newer ones make of a password, here of none.
fn long_hash(salt: &[u8], with: &[u8]) -> [u8; 32] {
    let mut k = sha256::raw(&[salt, with].concat()).to_vec();
    let mut i = 0;
    loop {
        let mut e = [&k[..], with].concat().repeat(64);
        Aes::new(&k[..16]).make(&k[16..32], &mut e);
        k = match e[..16].iter().map(|b| *b as u32).sum::<u32>() % 3 {
            0 => sha256::raw(&e).to_vec(),
            1 => sha512(&e, &FIRST_SHORT)[..48].to_vec(),
            _ => sha512(&e, &FIRST),
        };
        i += 1;
        if i >= 64 && e[e.len() - 1] as usize <= i - 32 {
            return std::array::from_fn(|i| k[i]);
        }
    }
}

struct Aes {
    keys: Vec<[u8; 16]>,
    to: [u8; 256],
    from: [u8; 256],
}

fn twice(b: u8) -> u8 {
    b << 1 ^ if b & 128 != 0 { 0x1b } else { 0 }
}

impl Aes {
    fn new(key: &[u8]) -> Aes {
        let (mut to, mut from) = ([0u8; 256], [0u8; 256]);
        // Walks through all numbers with one, and through what undoes them with the other.
        let (mut p, mut q) = (1u8, 1u8);
        loop {
            p ^= twice(p);
            q ^= q << 1;
            q ^= q << 2;
            q ^= q << 4;
            if q & 128 != 0 {
                q ^= 9;
            }
            to[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
            if p == 1 {
                break;
            }
        }
        to[0] = 0x63;
        (0..256).for_each(|i| from[to[i] as usize] = i as u8);
        let n = key.len() / 4;
        let mut w: Vec<[u8; 4]> = key.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        let mut round = 1u8;
        for i in n..4 * (n + 7) {
            let mut t = w[i - 1];
            if i % n == 0 {
                t.rotate_left(1);
                t = t.map(|b| to[b as usize]);
                t[0] ^= round;
                round = twice(round);
            } else if n > 6 && i % n == 4 {
                t = t.map(|b| to[b as usize]);
            }
            w.push(std::array::from_fn(|k| t[k] ^ w[i - n][k]));
        }
        let keys = w.chunks_exact(4).map(|c| std::array::from_fn(|i| c[i / 4][i % 4])).collect();
        Aes { keys, to, from }
    }

    /// Each block goes into the next.
    fn make(&self, first: &[u8], d: &mut [u8]) {
        let mut last: [u8; 16] = std::array::from_fn(|i| first[i]);
        for b in d.chunks_exact_mut(16) {
            let mut s: [u8; 16] = std::array::from_fn(|i| b[i] ^ last[i] ^ self.keys[0][i]);
            for (r, key) in self.keys.iter().enumerate().skip(1) {
                let t: [u8; 16] = std::array::from_fn(|i| self.to[s[(i + i % 4 * 4) % 16] as usize]);
                s = t;
                if r + 1 < self.keys.len() {
                    for c in s.chunks_exact_mut(4) {
                        let (all, v) = (c[0] ^ c[1] ^ c[2] ^ c[3], [c[0], c[1], c[2], c[3]]);
                        (0..4).for_each(|i| c[i] ^= all ^ twice(v[i] ^ v[(i + 1) % 4]));
                    }
                }
                s.iter_mut().zip(key).for_each(|(s, k)| *s ^= k);
            }
            b.copy_from_slice(&s);
            last = s;
        }
    }

    fn undo(&self, first: &[u8], d: &mut [u8]) {
        // Nine, eleven, thirteen and fourteen times each number.
        let many: [[u8; 4]; 256] = std::array::from_fn(|i| {
            let one = i as u8;
            let (two, four) = (twice(one), twice(twice(one)));
            let eight = twice(four);
            [eight ^ four ^ two, eight ^ two ^ one, eight ^ four ^ one, eight ^ one]
        });
        let mut last: [u8; 16] = std::array::from_fn(|i| first[i]);
        let n = self.keys.len() - 1;
        for b in d.chunks_exact_mut(16) {
            let was: [u8; 16] = std::array::from_fn(|i| b[i]);
            let mut s: [u8; 16] = std::array::from_fn(|i| was[i] ^ self.keys[n][i]);
            for r in (0..n).rev() {
                let t: [u8; 16] = std::array::from_fn(|i| self.from[s[(i + 16 - i % 4 * 4) % 16] as usize] ^ self.keys[r][i]);
                s = t;
                if r > 0 {
                    for c in s.chunks_exact_mut(4) {
                        let v = [0, 1, 2, 3].map(|i| many[c[i] as usize]);
                        (0..4).for_each(|i| c[i] = v[i][0] ^ v[(i + 1) % 4][1] ^ v[(i + 2) % 4][2] ^ v[(i + 3) % 4][3]);
                    }
                }
            }
            (0..16).for_each(|i| b[i] = s[i] ^ last[i]);
            last = was;
        }
    }
}

/// SHA-512, and SHA-384 with other numbers to begin with.
fn sha512(data: &[u8], first: &[u64; 8]) -> Vec<u8> {
    let mut h = *first;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 128 != 112 {
        msg.push(0);
    }
    msg.extend((data.len() as u128 * 8).to_be_bytes());
    for block in msg.chunks_exact(128) {
        let mut w = [0u64; 80];
        for (w, b) in w.iter_mut().zip(block.as_chunks::<8>().0) {
            *w = u64::from_be_bytes(*b);
        }
        for i in 16..80 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let a = a.rotate_right(1) ^ a.rotate_right(8) ^ (a >> 7);
            let b = b.rotate_right(19) ^ b.rotate_right(61) ^ (b >> 6);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = h;
        for i in 0..80 {
            let [a, b, c, d, e, f, g, last] = v;
            let one =
                last.wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let two = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            v = [one.wrapping_add(two), a, b, c, d.wrapping_add(one), e, f, g];
        }
        h.iter_mut().zip(v).for_each(|(h, v)| *h = h.wrapping_add(v));
    }
    h.iter().flat_map(|v| v.to_be_bytes()).collect()
}

const K: [u64; 80] = [
    0x428a2f98d728ae22,
    0x7137449123ef65cd,
    0xb5c0fbcfec4d3b2f,
    0xe9b5dba58189dbbc,
    0x3956c25bf348b538,
    0x59f111f1b605d019,
    0x923f82a4af194f9b,
    0xab1c5ed5da6d8118,
    0xd807aa98a3030242,
    0x12835b0145706fbe,
    0x243185be4ee4b28c,
    0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f,
    0x80deb1fe3b1696b1,
    0x9bdc06a725c71235,
    0xc19bf174cf692694,
    0xe49b69c19ef14ad2,
    0xefbe4786384f25e3,
    0x0fc19dc68b8cd5b5,
    0x240ca1cc77ac9c65,
    0x2de92c6f592b0275,
    0x4a7484aa6ea6e483,
    0x5cb0a9dcbd41fbd4,
    0x76f988da831153b5,
    0x983e5152ee66dfab,
    0xa831c66d2db43210,
    0xb00327c898fb213f,
    0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2,
    0xd5a79147930aa725,
    0x06ca6351e003826f,
    0x142929670a0e6e70,
    0x27b70a8546d22ffc,
    0x2e1b21385c26c926,
    0x4d2c6dfc5ac42aed,
    0x53380d139d95b3df,
    0x650a73548baf63de,
    0x766a0abb3c77b2a8,
    0x81c2c92e47edaee6,
    0x92722c851482353b,
    0xa2bfe8a14cf10364,
    0xa81a664bbc423001,
    0xc24b8b70d0f89791,
    0xc76c51a30654be30,
    0xd192e819d6ef5218,
    0xd69906245565a910,
    0xf40e35855771202a,
    0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8,
    0x1e376c085141ab53,
    0x2748774cdf8eeb99,
    0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63,
    0x4ed8aa4ae3418acb,
    0x5b9cca4f7763e373,
    0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc,
    0x78a5636f43172f60,
    0x84c87814a1f0ab72,
    0x8cc702081a6439ec,
    0x90befffa23631e28,
    0xa4506cebde82bde9,
    0xbef9a3f7b2c67915,
    0xc67178f2e372532b,
    0xca273eceea26619c,
    0xd186b8c721c0c207,
    0xeada7dd6cde0eb1e,
    0xf57d4f7fee6ed178,
    0x06f067aa72176fba,
    0x0a637dc5a2c898a6,
    0x113f9804bef90dae,
    0x1b710b35131c471b,
    0x28db77f523047d84,
    0x32caab7b40c72493,
    0x3c9ebe0a15c9bebc,
    0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6,
    0x597f299cfc657e2a,
    0x5fcb6fab3ad6faec,
    0x6c44198c4a475817,
];
const FIRST: [u64; 8] =
    [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179];
const FIRST_SHORT: [u64; 8] =
    [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known() {
        let hex = super::super::hex;
        // The examples of the standards.
        assert_eq!(rc4(b"Key", b"Plaintext"), hex(b"BBF316E8D940AF0AD3"));
        assert_eq!(sha512(b"abc", &FIRST)[..8], hex(b"ddaf35a193617aba"));
        assert_eq!(sha512(b"abc", &FIRST_SHORT)[..8], hex(b"cb00753f45a35e8b"));
        for (key, to) in [
            ("000102030405060708090a0b0c0d0e0f", "69c4e0d86a7b0430d8cdb78070b4c55a"),
            ("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f", "8ea2b7ca516745bfeafc49904b496089"),
        ] {
            let (aes, plain) = (Aes::new(&hex(key.as_bytes())), hex(b"00112233445566778899aabbccddeeff"));
            let mut d = plain.repeat(1);
            aes.make(&[0; 16], &mut d);
            assert_eq!(d, hex(to.as_bytes()));
            let mut d = plain.repeat(3);
            aes.make(&[7; 16], &mut d);
            aes.undo(&[7; 16], &mut d);
            assert_eq!(d, plain.repeat(3));
        }
    }
}
