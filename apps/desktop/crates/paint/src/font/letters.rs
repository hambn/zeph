//! Which glyph stands for a character, or for several.

use super::Font;
use super::bytes::{i16_at, tables, u16_at, u32_at};
use sys::Map;

impl Font {
    pub fn glyph(&self, c: char) -> u16 {
        if (c as usize) < 128 { self.ascii[c as usize] } else { self.search_cmap(c as u32) }
    }

    pub(super) fn search_cmap(&self, c: u32) -> u16 {
        glyph_of(&self.data, self.cmap, c as usize)
    }

    /// Whether the font in a file can draw `c`, without reading the rest of it.
    pub fn covers(file: &std::path::Path, c: char) -> bool {
        let look = || {
            let d = Map::file(file).ok()?;
            let t = tables(&d).filter(|t| t.contains_key(b"glyf") || t.contains_key(b"CFF "))?;
            Some(glyph_of(&d, best_cmap(&d, t.get(b"cmap")?.0)?, c as usize) != 0)
        };
        look().unwrap_or(false)
    }

    /// The name of the family a file has the regular letters of.
    #[cfg(windows)]
    pub fn family(file: &std::path::Path) -> Option<String> {
        let d = Map::file(file).ok()?;
        let t = tables(&d).filter(|t| t.contains_key(b"glyf"))?;
        let map = best_cmap(&d, t.get(b"cmap")?.0)?;
        let os2 = t.get(b"OS/2")?.0;
        // Neither italic nor of another weight, and with letters in it.
        if u16_at(&d, os2 + 62) & 0x21 != 0 || !(350..=450).contains(&u16_at(&d, os2 + 4)) || ['a', 'W'].iter().any(|c| glyph_of(&d, map, *c as usize) == 0) {
            return None;
        }
        let names = t.get(b"name")?.0;
        let text = names + u16_at(&d, names + 4);
        let find = |id: usize| {
            (0..u16_at(&d, names + 2)).map(|i| names + 6 + i * 12).find(|r| (u16_at(&d, *r), u16_at(&d, r + 4), u16_at(&d, r + 6)) == (3, 0x409, id)).map(|r| {
                let at = text + u16_at(&d, r + 10);
                let w: Vec<u16> = (0..u16_at(&d, r + 8) / 2).map(|i| u16_at(&d, at + i * 2) as u16).collect();
                String::from_utf16_lossy(&w)
            })
        };
        find(16).or_else(|| find(1))
    }

    pub fn kerning(&self, a: u16, b: u16) -> f32 {
        let d = &self.data[..];
        for &t in &self.kern {
            let Some(cover) = coverage(d, t + u16_at(d, t + 2), a) else { continue };
            let (f1, f2) = (u16_at(d, t + 4), u16_at(d, t + 6));
            let size = 2 * (f1.count_ones() + f2.count_ones()) as usize;
            // Where the x advance sits inside the first value record.
            let skip = 2 * (f1 & 3).count_ones() as usize;
            if f1 & 4 == 0 {
                continue;
            }
            if u16_at(d, t) == 1 {
                let set = t + u16_at(d, t + 10 + cover * 2);
                let step = 2 + size;
                let (mut lo, mut hi) = (0, u16_at(d, set));
                while lo < hi {
                    let m = (lo + hi) / 2;
                    let r = set + 2 + m * step;
                    match u16_at(d, r).cmp(&(b as usize)) {
                        std::cmp::Ordering::Less => lo = m + 1,
                        std::cmp::Ordering::Greater => hi = m,
                        std::cmp::Ordering::Equal => return i16_at(d, r + 2 + skip),
                    }
                }
            } else {
                let c1 = class_of(d, t + u16_at(d, t + 8), a);
                let c2 = class_of(d, t + u16_at(d, t + 10), b);
                let n2 = u16_at(d, t + 14);
                let v = i16_at(d, t + 16 + (c1 * n2 + c2) * size + skip);
                if v != 0.0 {
                    return v;
                }
            }
        }
        0.0
    }

    /// The lookups a feature uses, of the table at `t`.
    pub(super) fn feature(&self, t: usize, feature: &[u8; 4]) -> Vec<usize> {
        let d = &self.data[..];
        let features = t + u16_at(d, t + 6);
        let mut ids: Vec<usize> = Vec::new();
        for i in 0..u16_at(d, features) {
            let r = features + 2 + i * 6;
            if d.get(r..r + 4) == Some(feature) {
                let f = features + u16_at(d, r + 4);
                ids.extend((0..u16_at(d, f + 2)).map(|j| u16_at(d, f + 4 + j * 2)));
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Subtables of one lookup type used by a feature.
    pub(super) fn lookups(&self, table: &[u8; 4], feature: &[u8; 4], kind: usize, extension: usize) -> Vec<usize> {
        let Some(t) = self.table(table) else { return Vec::new() };
        let d = &self.data[..];
        let list = t + u16_at(d, t + 8);
        let mut out = Vec::new();
        for id in self.feature(t, feature) {
            let l = list + u16_at(d, list + 2 + id * 2);
            let ty = u16_at(d, l);
            for j in 0..u16_at(d, l + 4) {
                let s = l + u16_at(d, l + 6 + j * 2);
                if ty == kind {
                    out.push(s);
                } else if ty == extension && u16_at(d, s + 2) == kind {
                    out.push(s + u32_at(d, s + 4));
                }
            }
        }
        out
    }
}

/// The glyph for a character, looked up in the character map at `t`.
pub(super) fn glyph_of(d: &[u8], t: usize, c: usize) -> u16 {
    if u16_at(d, t) == 12 {
        let (mut lo, mut hi) = (0, u32_at(d, t + 12));
        while lo < hi {
            let m = (lo + hi) / 2;
            let g = t + 16 + m * 12;
            if c < u32_at(d, g) {
                hi = m;
            } else if c > u32_at(d, g + 4) {
                lo = m + 1;
            } else {
                return (u32_at(d, g + 8) + c - u32_at(d, g)) as u16;
            }
        }
        return 0;
    }
    if c > 0xffff {
        return 0;
    }
    let n = u16_at(d, t + 6);
    let (mut lo, mut hi) = (0, n / 2);
    while lo < hi {
        let m = (lo + hi) / 2;
        if u16_at(d, t + 14 + m * 2) < c { lo = m + 1 } else { hi = m }
    }
    let start = u16_at(d, t + 16 + n + lo * 2);
    if lo * 2 >= n || c < start {
        return 0;
    }
    let delta = u16_at(d, t + 16 + n * 2 + lo * 2);
    let at = t + 16 + n * 3 + lo * 2;
    let range = u16_at(d, at);
    let g = if range == 0 { c } else { u16_at(d, at + range + (c - start) * 2) };
    if g == 0 { 0 } else { (g + delta) as u16 }
}

pub(super) fn best_cmap(d: &[u8], t: usize) -> Option<usize> {
    let mut best = None;
    for i in 0..u16_at(d, t + 2) {
        let r = t + 4 + i * 8;
        let (p, e) = (u16_at(d, r), u16_at(d, r + 2));
        let s = t + u32_at(d, r + 4);
        let rank = match (p, e, u16_at(d, s)) {
            (3, 10, 12) | (0, 4 | 6, 12) => 2,
            (3, 1, 4) | (0, _, 4) => 1,
            _ => continue,
        };
        if best.is_none_or(|b: (i32, usize)| rank > b.0) {
            best = Some((rank, s));
        }
    }
    best.map(|b| b.1)
}

pub(super) fn coverage(d: &[u8], t: usize, g: u16) -> Option<usize> {
    let g = g as usize;
    let (mut lo, mut hi) = (0, u16_at(d, t + 2));
    let ranges = u16_at(d, t) == 2;
    while lo < hi {
        let m = (lo + hi) / 2;
        let r = t + 4 + m * if ranges { 6 } else { 2 };
        let (a, b) = (u16_at(d, r), if ranges { u16_at(d, r + 2) } else { u16_at(d, r) });
        if g < a {
            hi = m;
        } else if g > b {
            lo = m + 1;
        } else {
            return Some(if ranges { u16_at(d, r + 4) + g - a } else { m });
        }
    }
    None
}

fn class_of(d: &[u8], t: usize, g: u16) -> usize {
    let g = g as usize;
    if u16_at(d, t) == 1 {
        let first = u16_at(d, t + 2);
        return if g >= first && g < first + u16_at(d, t + 4) { u16_at(d, t + 6 + (g - first) * 2) } else { 0 };
    }
    let (mut lo, mut hi) = (0, u16_at(d, t + 2));
    while lo < hi {
        let m = (lo + hi) / 2;
        let r = t + 4 + m * 6;
        if g < u16_at(d, r) {
            hi = m;
        } else if g > u16_at(d, r + 2) {
            lo = m + 1;
        } else {
            return u16_at(d, r + 4);
        }
    }
    0
}
