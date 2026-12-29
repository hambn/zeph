//! Glyphs with colours of their own: pictures inside the font, or outlines
//! laid over each other, each in one colour.

use super::Font;
use super::bytes::{u16_at, u32_at};
use crate::canvas::{over, scale};
use crate::path::Matrix;
use crate::picture::Picture;

/// How wide an emoji is, to the size of the text.
pub const WIDTH: f32 = 1.18;

/// A glyph in colour, and where its corner is from the start of the baseline.
#[derive(Default)]
pub struct Colored {
    pub picture: Picture,
    pub x: f32,
    pub y: f32,
}

impl Font {
    pub fn is_color(&self) -> bool {
        self.tables.contains_key(b"CBDT") || self.tables.contains_key(b"COLR")
    }

    /// Whether this glyph is one with colours. Such fonts have plain ones as well.
    pub fn has_colors(&self, g: u16) -> bool {
        self.tables.contains_key(b"CBDT") || self.first_layer(g).is_some()
    }

    /// The glyph in colour for text of `px` pixels.
    pub fn colored(&self, g: u16, px: f32) -> Option<Colored> {
        if self.tables.contains_key(b"COLR") {
            return self.layers(g, px);
        }
        let p = crate::png::decode(self.bitmap(g)?)?;
        let picture = p.resized((px * 1.17).round() as usize, (px * 1.17 * p.h as f32 / p.w as f32).round() as usize);
        Some(Colored { picture, x: 0.0, y: -px * 0.93 })
    }

    /// Where each of the glyphs of one emoji starts, and how wide all of it is.
    pub fn side_by_side(&self, glyphs: &[u16], px: f32) -> (Vec<f32>, f32) {
        if !self.tables.contains_key(b"COLR") {
            return (vec![0.0; glyphs.len()], px * WIDTH);
        }
        let k = px / self.units;
        let placed = self.placed(glyphs);
        let total = placed.iter().map(|p| p.1 * k).sum::<f32>();
        // Such fonts leave more space around an emoji than text needs.
        let spare = (total - px * WIDTH).clamp(0.0, px * 0.2);
        let mut x = -spare / 2.0;
        let starts = placed.iter().map(|(dx, advance)| {
            x += advance * k;
            x + (dx - advance) * k
        });
        (starts.collect(), total - spare)
    }

    /// Where the layers of a glyph start, and how many it has.
    fn first_layer(&self, g: u16) -> Option<(usize, usize)> {
        let t = self.table(b"COLR")?;
        let d = &self.data[..];
        let bases = t + u32_at(d, t + 4);
        let (mut lo, mut hi) = (0, u16_at(d, t + 2));
        while lo < hi {
            let m = (lo + hi) / 2;
            if u16_at(d, bases + m * 6) < g as usize { lo = m + 1 } else { hi = m }
        }
        let base = bases + lo * 6;
        let found = lo < u16_at(d, t + 2) && u16_at(d, base) == g as usize;
        found.then(|| (t + u32_at(d, t + 8) + u16_at(d, base + 2) * 4, u16_at(d, base + 4)))
    }

    fn layers(&self, g: u16, px: f32) -> Option<Colored> {
        let (first, count) = self.first_layer(g)?;
        let colors = self.table(b"CPAL")?;
        let d = &self.data[..];
        let palette = colors + u32_at(d, colors + 8) + u16_at(d, colors + 12) * 4;
        let k = px / self.units;
        // Room for all of it, as only positive coordinates are filled.
        let (left, top) = ((px * 0.25).ceil(), (px * 1.25).ceil());
        let (w, h) = ((px * 1.8).ceil() as usize, (px * 1.7).ceil() as usize);
        let mut p = Picture::new(w, h);
        for i in 0..count {
            let l = first + i * 4;
            let c = palette + u16_at(d, l + 2) * 4;
            let color = match d.get(c..c + 4) {
                Some(&[b, g, r, a]) if u16_at(d, l + 2) != 0xffff => scale(u32::from_be_bytes([255, r, g, b]), a as u32),
                _ => 0xff00_0000,
            };
            let mask = self.outline(u16_at(d, l) as u16).fill(&Matrix([k, 0.0, 0.0, -k, left, top]), false, w, h);
            for y in 0..mask.h {
                let row = (mask.y as usize + y) * w + mask.x as usize;
                for (to, m) in p.px[row..row + mask.w].iter_mut().zip(&mask.data[y * mask.w..]) {
                    if *m > 0 {
                        *to = over(*to, scale(color, *m as u32));
                    }
                }
            }
        }
        Some(Colored { picture: p, x: -left, y: -top })
    }

    /// The PNG for a glyph.
    fn bitmap(&self, g: u16) -> Option<&[u8]> {
        let (c, dt) = (self.table(b"CBLC")?, self.table(b"CBDT")?);
        let d = &self.data[..];
        let sizes = u32_at(d, c + 4);
        let s = c + 8 + (sizes.checked_sub(1)?) * 48;
        let (list, n) = (c + u32_at(d, s), u32_at(d, s + 8));
        for i in 0..n {
            let r = list + i * 8;
            let (first, last) = (u16_at(d, r), u16_at(d, r + 2));
            let g = g as usize;
            if g < first || g > last {
                continue;
            }
            let sub = list + u32_at(d, r + 4);
            let (kind, image, data) = (u16_at(d, sub), u16_at(d, sub + 2), dt + u32_at(d, sub + 4));
            let at = match kind {
                1 => data + u32_at(d, sub + 8 + (g - first) * 4),
                3 => data + u16_at(d, sub + 8 + (g - first) * 2),
                _ => continue,
            };
            let skip = match image {
                17 => 5,
                18 => 8,
                19 => 0,
                _ => continue,
            };
            let len = u32_at(d, at + skip);
            return d.get(at + skip + 4..at + skip + 4 + len);
        }
        None
    }
}
