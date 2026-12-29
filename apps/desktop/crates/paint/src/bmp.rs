//! Reading bitmaps, the plain picture format of Windows. Also as they are on
//! its clipboard, where the part that says it is a file is missing.

use crate::picture::{MAX_PIXELS, Picture};

/// A file, with "BM" at its beginning.
pub fn decode(d: &[u8]) -> Option<Picture> {
    let from = u32::from_le_bytes(d.get(10..14)?.try_into().ok()?) as usize;
    read(d.get(14..)?, from.checked_sub(14))
}

/// `from` is where the pixels begin; without it, right after the rest.
pub fn read(d: &[u8], from: Option<usize>) -> Option<Picture> {
    let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let head = n(0)? as usize;
    if head < 40 {
        return None;
    }
    let (w, h) = (n(4)? as i32, n(8)? as i32);
    let (bits, packed) = ((n(12)? >> 16) as usize, n(16)?);
    let (wide, high) = (usize::try_from(w).ok().filter(|w| *w > 0)?, h.unsigned_abs() as usize);
    if high == 0 || wide.checked_mul(high)? > MAX_PIXELS || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) || !matches!(packed, 0 | 3 | 6) {
        return None;
    }
    // Which bits are red, green, blue and see-through.
    let masks = match (packed, bits) {
        (0, 16) => [0x7c00, 0x3e0, 0x1f, 0],
        (0, _) => [0xff0000, 0xff00, 0xff, 0],
        _ => [n(40)?, n(44)?, n(48)?, if head >= 56 || packed == 6 { n(52)? } else { 0 }],
    };
    let after = head + if head > 40 { 0 } else { match packed { 3 => 12, 6 => 16, _ => 0 } };
    let named = n(32)? as usize;
    let colors = if bits > 8 { named } else if named == 0 { 1 << bits } else { named.min(1 << bits) };
    let px = d.get(from.unwrap_or(after + colors.min(256) * 4)..)?;
    let line = (wide * bits).div_ceil(32) * 4;
    if px.len() < line.checked_mul(high)? {
        return None;
    }
    let part = |v: u32, m: u32| if m == 0 { 0 } else { ((v & m) >> m.trailing_zeros()) as u64 * 255 / (m >> m.trailing_zeros()) as u64 } as u32;
    let mut p = Picture::new(wide, high);
    for y in 0..high {
        let l = &px[if h < 0 { y } else { high - 1 - y } * line..][..line];
        for (x, out) in p.px[y * wide..][..wide].iter_mut().enumerate() {
            let v = match bits {
                32 => u32::from_le_bytes([l[x * 4], l[x * 4 + 1], l[x * 4 + 2], l[x * 4 + 3]]),
                24 => u32::from_le_bytes([l[x * 3], l[x * 3 + 1], l[x * 3 + 2], 0]),
                16 => u16::from_le_bytes([l[x * 2], l[x * 2 + 1]]) as u32,
                _ => {
                    let k = l[x * bits / 8] as usize >> (8 - bits - x * bits % 8) & ((1 << bits) - 1);
                    n(after + k * 4).unwrap_or(0)
                }
            };
            let a = if masks[3] == 0 { 255 } else { part(v, masks[3]) };
            let c = |m: u32| part(v, m) * a / 255;
            *out = a << 24 | c(masks[0]) << 16 | c(masks[1]) << 8 | c(masks[2]);
        }
    }
    // Programs often leave the see-through part empty when nothing is.
    if masks[3] != 0 && p.px.iter().all(|p| p >> 24 == 0) && px.iter().any(|b| *b != 0) {
        let mut solid = d.to_vec();
        solid[52..56].fill(0);
        return read(&solid, from.or(Some(after + colors.min(256) * 4)));
    }
    Some(p)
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
        assert!(read(&d[..45], None).is_none() && decode(b"BM").is_none());
    }
}
