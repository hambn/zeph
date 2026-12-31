//! Numbers as font files write them, and where each table stands.

use std::collections::HashMap;

pub(super) fn u16_at(d: &[u8], i: usize) -> usize {
    d.get(i..i + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize)
}

pub(super) fn i16_at(d: &[u8], i: usize) -> f32 {
    u16_at(d, i) as u16 as i16 as f32
}

pub(super) fn u32_at(d: &[u8], i: usize) -> usize {
    d.get(i..i + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

pub(super) fn f2dot14(d: &[u8], i: usize) -> f32 {
    i16_at(d, i) / 16384.0
}

/// Where each table of a font is, and its length.
pub(super) fn tables(d: &[u8]) -> Option<HashMap<[u8; 4], (usize, usize)>> {
    let base = if d.starts_with(b"ttcf") { u32_at(d, 12) } else { 0 };
    let mut tables = HashMap::new();
    for i in 0..u16_at(d, base + 4) {
        let r = base + 12 + i * 16;
        let tag: [u8; 4] = d.get(r..r + 4)?.try_into().ok()?;
        let (off, len) = (u32_at(d, r + 8), u32_at(d, r + 12));
        // The last one may have been cut a little short.
        if off < d.len() {
            tables.insert(tag, (off, len.min(d.len() - off)));
        }
    }
    Some(tables)
}
