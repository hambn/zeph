//! Reading bitmaps, the plain picture format of Windows. Also as they are on
//! its clipboard, where the part that says it is a file is missing.

use crate::picture::Picture;
use crate::shrink::{Ask, Shrink};
use crate::source::Source;

/// A file, with "BM" at its beginning.
pub fn open(s: &mut Source, ask: &Ask) -> Option<Picture> {
    s.seek(10)?;
    let from = u32::from_le_bytes(s.take(4)?.try_into().ok()?);
    lines(s, 14, Some(from as u64), ask, true)
}

/// `from` is where the pixels begin; without it, right after the rest.
pub fn read(d: &[u8], from: Option<usize>) -> Option<Picture> {
    lines(&mut Source::of(d), 0, from.map(|n| n as u64), &Ask::ALL, true)
}

/// `clear`: some of it may be see-through.
fn lines(s: &mut Source, begin: u64, from: Option<u64>, ask: &Ask, clear: bool) -> Option<Picture> {
    s.seek(begin)?;
    // All there can be before the pixels.
    let top = s.ahead(124 + 16 + 1024);
    let top = top[..top.len().min(124 + 16 + 1024)].to_vec();
    let n = |i: usize| Some(u32::from_le_bytes(top.get(i..i + 4)?.try_into().ok()?));
    let head = n(0)? as usize;
    if !(40..=124).contains(&head) {
        return None;
    }
    let (w, h) = (n(4)? as i32, n(8)? as i32);
    let (bits, packed) = ((n(12)? >> 16) as usize, n(16)?);
    let (wide, high) = (usize::try_from(w).ok()?, h.unsigned_abs() as usize);
    if !ask.sane(wide, high) || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) || !matches!(packed, 0 | 3 | 6) {
        return None;
    }
    // Which bits are red, green, blue and see-through.
    let mut masks = match (packed, bits) {
        (0, 16) => [0x7c00, 0x3e0, 0x1f, 0],
        (0, _) => [0xff0000, 0xff00, 0xff, 0],
        _ => [n(40)?, n(44)?, n(48)?, if head >= 56 || packed == 6 { n(52)? } else { 0 }],
    };
    if !clear {
        masks[3] = 0;
    }
    let after = head + if head > 40 { 0 } else { match packed { 3 => 12, 6 => 16, _ => 0 } };
    let named = n(32)? as usize;
    let colors = if bits > 8 { named } else if named == 0 { 1 << bits } else { named.min(1 << bits) };
    let first = from.unwrap_or(begin + (after + colors.min(256) * 4) as u64);
    let line = (wide * bits).div_ceil(32) * 4;
    if s.len() < first + (line * high) as u64 {
        return None;
    }
    let part = |v: u32, m: u32| if m == 0 { 0 } else { ((v & m) >> m.trailing_zeros()) as u64 * 255 / (m >> m.trailing_zeros()) as u64 } as u32;
    let color = |v: u32| {
        let a = if masks[3] == 0 { 255 } else { part(v, masks[3]) };
        let c = |m: u32| part(v, m) * a / 255;
        a << 24 | c(masks[0]) << 16 | c(masks[1]) << 8 | c(masks[2])
    };
    let list: Vec<u32> = if bits > 8 { Vec::new() } else { (0..1 << bits).map(|k| color(n(after + k * 4).unwrap_or(0))).collect() };
    let plain = masks == [0xff0000, 0xff00, 0xff, 0];
    let mut out = Shrink::new(wide, high, ask);
    let (_, _, y0, y1) = ask.reach(wide, high);
    let mut px = vec![0; wide];
    let (mut any, mut seen) = (false, false);
    for y in y0..y1 {
        s.seek(first + (if h < 0 { y } else { high - 1 - y } * line) as u64)?;
        let l = s.ahead(line).get(..line)?;
        match bits {
            32 => px.iter_mut().zip(l.as_chunks::<4>().0).for_each(|(o, c)| {
                let v = u32::from_le_bytes(*c);
                *o = if plain { v | 0xff00_0000 } else { color(v) };
            }),
            24 => px.iter_mut().zip(l.as_chunks::<3>().0).for_each(|(o, c)| *o = color(u32::from_le_bytes([c[0], c[1], c[2], 0]))),
            16 => px.iter_mut().zip(l.as_chunks::<2>().0).for_each(|(o, c)| *o = color(u16::from_le_bytes(*c) as u32)),
            _ => px.iter_mut().enumerate().for_each(|(x, o)| *o = list[l[x * bits / 8] as usize >> (8 - bits - x * bits % 8) & ((1 << bits) - 1)]),
        }
        any |= masks[3] != 0 && l.iter().any(|b| *b != 0);
        seen |= masks[3] == 0 || px.iter().any(|p| p >> 24 != 0);
        out.row(y, &px);
    }
    // Programs often leave the see-through part empty when nothing is.
    if any && !seen {
        return lines(s, begin, from, ask, false);
    }
    Some(out.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn head(w: i32, h: i32, bits: u32, packed: u32) -> Vec<u8> {
        [40, w as u32, h as u32, 1 | bits << 16, packed, 0, 0, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect()
    }

    #[test]
    fn reads_bitmaps() {
        // Upwards, three bytes a pixel, each line filled up to four.
        let mut d = head(1, 2, 24, 0);
        d.extend([1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(read(&d, None).unwrap().px, [0xff060504, 0xff030201]);
        // Downwards, with the colours named.
        let mut d = head(2, -1, 32, 3);
        d.extend([0xff0000u32, 0xff00, 0xff, 0x112233, 0x445566].iter().flat_map(|n| n.to_le_bytes()));
        assert_eq!(read(&d, None).unwrap().px, [0xff112233, 0xff445566]);
        // Two colours from a list.
        let mut d = head(3, 1, 1, 0);
        d.extend([0u32, 0xffffff].iter().flat_map(|n| n.to_le_bytes()));
        d.extend([0b0100_0000, 0, 0, 0]);
        assert_eq!(read(&d, None).unwrap().px, [0xff000000, 0xffffffff, 0xff000000]);
        assert!(read(&d[..45], None).is_none() && open(&mut Source::of(b"BM"), &Ask::ALL).is_none());
    }
}
