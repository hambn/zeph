//! Fonts in documents, which leave out much of what a font has to have.

use super::Font;
use super::bytes::{i16_at, tables, u16_at, u32_at};
use std::sync::Arc;
use sys::Map;

impl Font {
    /// One of which only the outlines are sure to be there.
    pub fn bare(data: Vec<u8>) -> Option<Font> {
        let data = Arc::new(Map::of(data));
        let d: &[u8] = &data;
        let tables = tables(d)?;
        let at = |t: &[u8; 4]| tables.get(t).map(|t| t.0);
        let head = at(b"head")?;
        let loca = tables.get(b"loca")?;
        at(b"glyf")?;
        // What is said and what is there may be two things.
        let all = at(b"maxp").map_or(0, |m| u16_at(d, m + 4));
        let long_loca = match u16_at(d, head + 50) {
            1 => loca.1 != all * 2 + 2,
            0 => false,
            _ => loca.1 >= all * 4,
        };
        Some(Font {
            cmap: d.len(),
            long_loca,
            hmetrics: at(b"hhea").map_or(0, |h| u16_at(d, h + 34)),
            // Some say less than there are.
            glyphs: (loca.1 / if long_loca { 4 } else { 2 }).saturating_sub(1),
            units: u16_at(d, head + 18).max(1) as f32,
            ascent: at(b"hhea").map_or(0.0, |h| i16_at(d, h + 4)),
            descent: at(b"hhea").map_or(0.0, |h| i16_at(d, h + 6)),
            coords: Vec::new(),
            kern: Vec::new(),
            joins: Default::default(),
            zones: [(0.0, 0.0); 4],
            ascii: [0; 128],
            post: None,
            tables,
            data: data.clone(),
        })
    }

    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    /// Whether it has a table of its own for these.
    pub fn has_codes(&self, platform: usize, encoding: usize) -> bool {
        self.codes(platform, encoding).is_some()
    }

    fn codes(&self, platform: usize, encoding: usize) -> Option<usize> {
        let (d, t) = (&self.data[..], self.table(b"cmap")?);
        (0..u16_at(d, t + 2)).map(|i| t + 4 + i * 8).find(|r| (u16_at(d, *r), u16_at(d, r + 2)) == (platform, encoding)).map(|r| t + u32_at(d, r + 4))
    }

    /// The glyph for a code in one of its tables.
    pub fn coded(&self, platform: usize, encoding: usize, code: u32) -> u16 {
        self.codes(platform, encoding).map_or(0, |t| self.coded_in(t, code as usize))
    }

    /// The glyph for a code in whichever table has it.
    pub fn coded_anywhere(&self, code: u32) -> u16 {
        let d = &self.data[..];
        let Some(t) = self.table(b"cmap") else { return 0 };
        (0..u16_at(d, t + 2).min(20)).map(|i| self.coded_in(t + u32_at(d, t + 8 + i * 8), code as usize)).find(|g| *g > 0).unwrap_or(0)
    }

    fn coded_in(&self, t: usize, code: usize) -> u16 {
        let d = &self.data[..];
        match u16_at(d, t) {
            0 if code < 256 => d.get(t + 6 + code).copied().unwrap_or(0) as u16,
            6 => {
                let (first, n) = (u16_at(d, t + 6), u16_at(d, t + 8));
                if code >= first && code - first < n { u16_at(d, t + 10 + (code - first) * 2) as u16 } else { 0 }
            }
            4 | 12 => super::letters::glyph_of(d, t, code),
            _ => 0,
        }
    }

    /// The glyph with a name of its own.
    pub fn named(&self, name: &str) -> Option<u16> {
        let (d, t) = (&self.data[..], self.tables.get(b"post")?);
        let (t, end) = (t.0, t.0 + t.1);
        if u32_at(d, t) != 0x20000 {
            return None;
        }
        let n = u16_at(d, t + 32);
        let (mut at, mut which) = (t + 34 + n * 2, 258);
        while at < end {
            let long = *d.get(at)? as usize;
            if d.get(at + 1..at + 1 + long)? == name.as_bytes() {
                return (0..n).find(|g| u16_at(d, t + 34 + g * 2) == which).map(|g| g as u16);
            }
            (at, which) = (at + 1 + long, which + 1);
        }
        None
    }

    /// The glyph with one of the names that every font shares, by its number.
    pub fn shared(&self, name: usize) -> Option<u16> {
        let (d, t) = (&self.data[..], self.tables.get(b"post")?.0);
        match u32_at(d, t) {
            0x10000 => Some(name as u16),
            0x20000 => (0..u16_at(d, t + 32)).find(|g| u16_at(d, t + 34 + g * 2) == name).map(|g| g as u16),
            _ => None,
        }
    }
}
