//! Reads TrueType and OpenType files: outlines, variable weights, spacing, kerning and the
//! glyphs in colour of emoji fonts.

mod bare;
mod bytes;
pub mod cff;
pub mod color;
mod join;
mod letters;
pub mod names;
mod outline;
mod vary;

use bytes::{i16_at, tables, u16_at};
use letters::best_cmap;
use sys::Map;
use std::collections::HashMap;
use std::sync::Arc;

pub struct Font {
    data: Arc<Map>,
    tables: HashMap<[u8; 4], (usize, usize)>,
    cmap: usize,
    long_loca: bool,
    hmetrics: usize,
    pub glyphs: usize,
    pub units: f32,
    pub ascent: f32,
    pub descent: f32,
    /// Normalised position on each variation axis; empty for a static font.
    coords: Vec<f32>,
    /// Pair-adjustment subtables, already located.
    kern: Vec<usize>,
    /// Rules for emoji made of several characters.
    joins: [Vec<usize>; 2],
    /// Heights that small text is aligned to, lowest first, in font units:
    /// each is (flat edge, round overshoot).
    pub zones: [(f32, f32); 4],
    ascii: [u16; 128],
    /// Outlines that are written the other way.
    post: Option<cff::Outlines>,
}

impl Font {
    /// `weight` picks an instance of a variable font and is ignored otherwise.
    pub fn new(data: Arc<Map>, weight: f32) -> Option<Font> {
        let d: &[u8] = &data;
        let tables = tables(d)?;
        let head = tables.get(b"head")?.0;
        let hhea = tables.get(b"hhea")?.0;
        let post = tables.get(b"CFF ").and_then(|t| cff::Outlines::part(data.clone(), t.0, false));
        if post.is_none() && !tables.contains_key(b"glyf") && !tables.contains_key(b"CBDT") {
            return None;
        }
        let cmap = best_cmap(d, tables.get(b"cmap")?.0)?;
        let mut f = Font {
            cmap,
            long_loca: u16_at(d, head + 50) == 1,
            hmetrics: u16_at(d, hhea + 34),
            glyphs: u16_at(d, tables.get(b"maxp")?.0 + 4),
            units: u16_at(d, head + 18).max(1) as f32,
            ascent: i16_at(d, hhea + 4),
            descent: i16_at(d, hhea + 6),
            coords: Vec::new(),
            kern: Vec::new(),
            joins: Default::default(),
            zones: [(0.0, 0.0); 4],
            ascii: [0; 128],
            post,
            tables,
            data: data.clone(),
        };
        f.coords = f.axes(weight);
        f.kern = f.lookups(b"GPOS", b"kern", 2, 9);
        if f.is_color() {
            f.joins = f.join_rules();
        }
        for c in 0..128 {
            f.ascii[c] = f.search_cmap(c as u32);
        }
        if !f.is_color() {
            let top = |f: &Font, c: char| f.extent(f.glyph(c)).map_or(0.0, |e| e.1);
            let low = |f: &Font, c: char| f.extent(f.glyph(c)).map_or(0.0, |e| e.0);
            f.zones = [
                (0.0, low(&f, 'o')),
                (top(&f, 'x'), top(&f, 'o')),
                (top(&f, 'H'), top(&f, 'O')),
                (top(&f, 'l'), top(&f, 'f')),
            ];
        }
        Some(f)
    }

    pub fn is_variable(&self) -> bool {
        !self.coords.is_empty()
    }

    fn table(&self, tag: &[u8; 4]) -> Option<usize> {
        self.tables.get(tag).map(|t| t.0)
    }

    pub fn advance(&self, g: u16) -> f32 {
        let Some(t) = self.table(b"hmtx") else { return 0.0 };
        let i = (g as usize).min(self.hmetrics.saturating_sub(1));
        let base = u16_at(&self.data, t + i * 4) as f32;
        if self.coords.is_empty() {
            return base;
        }
        base + self.points(g).map_or(0.0, |p| p.2)
    }

    /// Let go of the parts of the file that were read.
    pub fn forget_pages(&self) {
        self.data.forget_pages();
    }
}

