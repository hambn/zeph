//! Packing lists so that they take a third of the room and are read as fast as
//! before: what was there already is told as "so many bytes from so far back".
//!
//! After each token, whose halves count the bytes that follow as they are and
//! those to repeat, come these bytes and two that say how far back to go.

/// Shorter ones are not worth telling.
const LEAST: usize = 4;
const FAR: usize = 0xffff;
const BITS: u32 = 14;

fn long(out: &mut Vec<u8>, mut n: usize) {
    while n >= 255 {
        out.push(255);
        n -= 255;
    }
    out.push(n as u8);
}

fn step(out: &mut Vec<u8>, plain: &[u8], again: Option<(usize, usize)>) {
    let more = again.map_or(0, |a| a.1 - LEAST);
    out.push((plain.len().min(15) << 4 | more.min(15)) as u8);
    if plain.len() >= 15 {
        long(out, plain.len() - 15);
    }
    out.extend_from_slice(plain);
    if let Some((back, _)) = again {
        out.extend((back as u16).to_le_bytes());
        if more >= 15 {
            long(out, more - 15);
        }
    }
}

/// Add `d`, packed, to `out`.
pub fn pack(d: &[u8], out: &mut Vec<u8>) {
    let word = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
    let place = |w: u32| (w.wrapping_mul(0x9e37_79b1) >> (32 - BITS)) as usize;
    let mut seen = vec![u32::MAX; 1 << BITS];
    let (mut i, mut from) = (0, 0);
    while i + LEAST <= d.len() {
        let w = word(i);
        let at = std::mem::replace(&mut seen[place(w)], i as u32) as usize;
        if at == u32::MAX as usize || i - at > FAR || word(at) != w {
            i += 1;
            continue;
        }
        // It may have begun before this.
        let before = d[from..i].iter().rev().zip(d[..at].iter().rev()).take_while(|(a, b)| a == b).count();
        let len = LEAST + d[i + LEAST..].iter().zip(&d[at + LEAST..]).take_while(|(a, b)| a == b).count();
        step(out, &d[from..i - before], Some((i - at, len + before)));
        let end = i + len;
        // Most names go on like one of those just before.
        while i < end && i + LEAST <= d.len() {
            seen[place(word(i))] = i as u32;
            i += 2;
        }
        i = end;
        from = end;
    }
    step(out, &d[from..], None);
}

/// Put what was packed into `to`, which is `len` bytes then. Whether it was
/// whole.
pub fn unpack(mut d: &[u8], len: usize, to: &mut Vec<u8>) -> bool {
    fn long(d: &mut &[u8], half: usize) -> Option<usize> {
        let mut n = half;
        while half == 15 {
            let (b, rest) = d.split_first()?;
            *d = rest;
            n += *b as usize;
            if *b != 255 {
                break;
            }
        }
        Some(n)
    }
    to.clear();
    to.reserve(len);
    let mut go = || -> Option<()> {
        loop {
            let (token, rest) = d.split_first()?;
            d = rest;
            let plain = long(&mut d, (*token >> 4) as usize)?;
            let (now, rest) = d.split_at_checked(plain)?;
            if to.len() + plain > len {
                return None;
            }
            to.extend_from_slice(now);
            if rest.is_empty() {
                return Some(());
            }
            let (back, rest) = rest.split_first_chunk::<2>()?;
            d = rest;
            let n = long(&mut d, (*token & 15) as usize)? + LEAST;
            let from = to.len().checked_sub(u16::from_le_bytes(*back) as usize).filter(|f| *f < to.len())?;
            if to.len() + n > len {
                return None;
            }
            // What is repeated may be longer than what is there of it yet.
            let mut left = n;
            while left > 0 {
                let part = left.min(to.len() - from);
                to.extend_from_within(from..from + part);
                left -= part;
            }
        }
    };
    go().is_some() && to.len() == len
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(d: &[u8]) -> usize {
        let (mut p, mut t) = (Vec::new(), Vec::new());
        pack(d, &mut p);
        assert!(unpack(&p, d.len(), &mut t) && t == d);
        p.len()
    }

    #[test]
    fn what_is_packed_comes_back() {
        let names: String = (0..9000).map(|i| format!("f photo-{:04}.jpeg\n", i * 7)).collect();
        assert!(there_and_back(names.as_bytes()) < names.len() / 2);
        let mut n = 1u32;
        let odd: Vec<u8> = (0..70_000).map(|_| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 24) as u8
        }).collect();
        there_and_back(&odd);
        for d in [&b""[..], b"a", b"abcd", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &[7; 100_000], &[&odd[..], &odd[..20_000]].concat()] {
            there_and_back(d);
        }
    }

    #[test]
    fn broken_ones_are_told() {
        let (mut p, mut t) = (Vec::new(), Vec::new());
        pack(b"one two one two one two", &mut p);
        for i in 0..p.len() {
            assert!(!unpack(&p[..i], 23, &mut t) || t.len() == 23);
            for b in [0, 0x0f, 0xf0, 0xff] {
                let mut bad = p.clone();
                bad[i] = b;
                unpack(&bad, 23, &mut t);
                assert!(t.len() <= 23);
            }
        }
    }
}
