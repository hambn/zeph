//! PNG, both ways.

use crate::canvas::Color;
use crate::picture::{MAX_PIXELS, Picture};
use sys::inflate::{deflate, zlib};

pub fn decode(d: &[u8]) -> Option<Picture> {
    let n = |i: usize| d.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
    let (w, h) = (n(16)?, n(20)?);
    let (depth, kind, interlaced) = (*d.get(24)? as usize, *d.get(25)?, *d.get(28)? == 1);
    if w == 0 || h == 0 || w.checked_mul(h)? > MAX_PIXELS {
        return None;
    }
    let (mut idat, mut plte, mut trns): (Vec<u8>, &[u8], &[u8]) = (Vec::new(), &[], &[]);
    let mut i = 8;
    while let Some(len) = n(i) {
        let body = d.get(i + 8..(i + 8).checked_add(len)?)?;
        match &d[i + 4..i + 8] {
            b"IDAT" => idat.extend_from_slice(body),
            b"PLTE" => plte = body,
            b"tRNS" => trns = body,
            b"IEND" => break,
            _ => {}
        }
        i += len + 12;
    }
    let channels = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let bits = channels * depth;
    let bpp = bits.div_ceil(8);
    let mut raw = zlib(&idat, (w * bits).div_ceil(8).checked_add(1)?.checked_mul(h)? * 2 + 64)?;
    drop(idat);
    let mut out = Picture::new(w, h);
    let passes: &[(usize, usize, usize, usize)] = if interlaced {
        &[(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
    } else {
        &[(0, 0, 1, 1)]
    };
    let key: Vec<usize> = trns.as_chunks::<2>().0.iter().map(|c| (c[0] as usize) << 8 | c[1] as usize).collect();
    let mut at = 0;
    for &(x0, y0, dx, dy) in passes {
        if x0 >= w || y0 >= h {
            continue;
        }
        let (pw, ph) = ((w - x0).div_ceil(dx), (h - y0).div_ceil(dy));
        let stride = (pw * bits).div_ceil(8);
        for y in 0..ph {
            let start = at + 1;
            unfilter(&mut raw, at, stride, bpp, y == 0)?;
            let row = &raw[start..start + stride];
            let base = (y0 + y * dy) * w + x0;
            for x in 0..pw {
                // The high byte is enough for 16-bit samples.
                let s = |c: usize| match depth {
                    8 => row[x * channels + c] as usize,
                    16 => row[(x * channels + c) * 2] as usize,
                    _ => {
                        let bit = x * depth;
                        row[bit / 8] as usize >> (8 - depth - bit % 8) & ((1 << depth) - 1)
                    }
                };
                let full = |c: usize| if depth < 8 { s(c) * 255 / ((1 << depth) - 1) } else { s(c) };
                let wide = |c: usize| if depth == 16 { s(c) << 8 | row[(x * channels + c) * 2 + 1] as usize } else { s(c) };
                let (r, g, b, a) = match kind {
                    0 => {
                        let v = full(0);
                        (v, v, v, if key.first() == Some(&wide(0)) { 0 } else { 255 })
                    }
                    2 => {
                        let hit = key.len() == 3 && (0..3).all(|c| key[c] == wide(c));
                        (s(0), s(1), s(2), if hit { 0 } else { 255 })
                    }
                    3 => {
                        let p = s(0);
                        let c = plte.get(p * 3..p * 3 + 3).unwrap_or(&[0, 0, 0]);
                        (c[0] as usize, c[1] as usize, c[2] as usize, trns.get(p).copied().unwrap_or(255) as usize)
                    }
                    4 => (s(0), s(0), s(0), s(1)),
                    _ => (s(0), s(1), s(2), s(3)),
                };
                out.px[base + x * dx] = Color((a << 24 | r << 16 | g << 8 | b) as u32).premul();
            }
            at += stride + 1;
        }
    }
    Some(out)
}

fn unfilter(raw: &mut [u8], at: usize, stride: usize, bpp: usize, first: bool) -> Option<()> {
    let kind = *raw.get(at)?;
    let start = at + 1;
    if start + stride > raw.len() {
        return None;
    }
    let (before, rest) = raw.split_at_mut(start);
    let row = &mut rest[..stride];
    // The previous row ends just before this one's filter byte.
    let up: &[u8] = if first { &[] } else { &before[start - 1 - stride..start - 1] };
    match kind {
        0 => {}
        1 => {
            for i in bpp..stride {
                row[i] = row[i].wrapping_add(row[i - bpp]);
            }
        }
        2 => {
            for (r, u) in row.iter_mut().zip(up) {
                *r = r.wrapping_add(*u);
            }
        }
        3 => {
            for i in 0..stride {
                let l = if i >= bpp { row[i - bpp] as u32 } else { 0 };
                let u = up.get(i).copied().unwrap_or(0) as u32;
                row[i] = row[i].wrapping_add(((l + u) / 2) as u8);
            }
        }
        4 => {
            for i in 0..stride {
                let a = if i >= bpp { row[i - bpp] as i32 } else { 0 };
                let b = up.get(i).copied().unwrap_or(0) as i32;
                let c = if i >= bpp && !up.is_empty() { up[i - bpp] as i32 } else { 0 };
                let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                let p = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
                row[i] = row[i].wrapping_add(p as u8);
            }
        }
        _ => return None,
    }
    Some(())
}

pub fn encode(w: usize, h: usize, px: &[u32]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 4 + 1));
    for row in px.chunks_exact(w).take(h) {
        raw.push(1);
        let mut last = [0u8; 4];
        for &p in row {
            let a = p >> 24;
            let un = |v: u32| if a == 0 { 0 } else { ((v * 255 + a / 2) / a).min(255) as u8 };
            let c = [un(p >> 16 & 255), un(p >> 8 & 255), un(p & 255), a as u8];
            for i in 0..4 {
                raw.push(c[i].wrapping_sub(last[i]));
            }
            last = c;
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8], body: &[u8]| {
        out.extend((body.len() as u32).to_be_bytes());
        let s = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let crc = crc32(&out[s..]);
        out.extend(crc.to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &deflate(&raw));
    chunk(b"IEND", &[]);
    out
}

fn crc32(d: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 }));
    !d.iter().fold(!0u32, |c, b| table[((c ^ *b as u32) & 255) as usize] ^ c >> 8)
}
