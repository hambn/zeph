//! Decoded images, and resizing them.

use crate::canvas::Color;
use crate::shrink::{Ask, Shrink};
use crate::source::Source;
use crate::{bmp, gif, jpeg, png, svg, webp};
use std::io::{Read, Seek};

/// Premultiplied ARGB pixels.
#[derive(Clone, Default)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// No picture this app shows needs more than this; larger ones are refused.
pub const MAX_PIXELS: usize = 1_000_000_000;
/// And that are kept at once.
pub const MOST_PIXELS: usize = 120_000_000;

impl Picture {
    pub fn new(w: usize, h: usize) -> Picture {
        Picture { w, h, px: vec![0; w * h] }
    }

    /// Decode whichever format `data` is. `size` is how large it will be shown,
    /// which vector pictures are drawn at.
    pub fn decode(data: &[u8], size: usize) -> Option<Picture> {
        Picture::of(Source::of(data), size, &Ask::ALL)
    }

    /// Read a picture as it is wanted, with little more memory than that takes.
    pub fn read(from: impl Read + Seek, ask: &Ask) -> Option<Picture> {
        Picture::of(Source::new(from), ask.w.max(ask.h), ask)
    }

    fn of(mut s: Source, size: usize, ask: &Ask) -> Option<Picture> {
        let head = s.ahead(4096);
        if head.starts_with(b"\x89PNG") {
            png::read(&mut s, ask)
        } else if head.starts_with(&[0xff, 0xd8]) {
            jpeg::read(&mut s, ask)
        } else if head.starts_with(b"BM") {
            bmp::open(&mut s, ask)
        } else if webp::is(head) {
            webp::read(&mut s, ask)
        } else if gif::is(head) {
            gif::read(&mut s, ask)
        } else {
            let head = &head[..head.len().min(4096)];
            let packed = head.starts_with(&[0x1f, 0x8b]);
            if !packed && !head.windows(4).any(|w| w == b"<svg" || w == b"<?xm") {
                return None;
            }
            let all = s.len();
            let d = s.take((all < 16 << 20).then_some(all as usize)?)?;
            let d = if packed { sys::inflate::gunzip(&d)? } else { d };
            if ask.part.is_some() { svg::part(&d, ask) } else { svg::render(&d, size) }
        }
    }

    /// Width and height without decoding the pixels. A drawing has none.
    pub fn measure(from: impl Read + Seek) -> Option<(usize, usize)> {
        let mut s = Source::new(from);
        let head = s.ahead(26);
        if head.starts_with(b"\x89PNG") {
            s.skip(16)?;
            return Some((s.be32()?, s.be32()?));
        }
        if head.starts_with(b"BM") {
            let n = |i: usize| Some(i32::from_le_bytes(head.get(i..i + 4)?.try_into().ok()?).unsigned_abs() as usize);
            return Some((n(18)?, n(22)?));
        }
        if webp::is(head) {
            return webp::measure(&mut s);
        }
        if gif::is(head) {
            return gif::measure(&mut s);
        }
        head.starts_with(&[0xff, 0xd8]).then(|| jpeg::measure(&mut s))?
    }

    pub fn sample(&self, x: f32, y: f32) -> u32 {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (((x - x0 as f32) * 256.0) as u32, ((y - y0 as f32) * 256.0) as u32);
        let lerp = |a: u32, b: u32, t: u32| {
            let rb = ((a & 0xff00ff) * (256 - t) + (b & 0xff00ff) * t) >> 8 & 0xff00ff;
            let ag = ((a >> 8 & 0xff00ff) * (256 - t) + (b >> 8 & 0xff00ff) * t) & 0xff00ff00;
            rb | ag
        };
        let at = |x: usize, y: usize| self.px[y * self.w + x];
        lerp(lerp(at(x0, y0), at(x1, y0), fx), lerp(at(x0, y1), at(x1, y1), fx), fy)
    }

    /// Resize with every source pixel weighted by how much of it is covered,
    /// which keeps icons crisp when shrinking.
    pub fn resized(&self, w: usize, h: usize) -> Picture {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.w, self.h) || self.w == 0 || self.h == 0 {
            return self.clone();
        }
        let mut s = Shrink::new(self.w, self.h, &Ask { w, h, part: Some([0.0, 0.0, 1.0, 1.0]) });
        self.px.chunks_exact(self.w).enumerate().for_each(|(j, r)| s.row(j, r));
        s.finish()
    }

    /// The largest size with the same shape that fits in `w` by `h`.
    pub fn fitted(&self, w: usize, h: usize, enlarge: bool) -> Picture {
        let k = (w as f32 / self.w as f32).min(h as f32 / self.h as f32);
        let k = if enlarge { k } else { k.min(1.0) };
        self.resized((self.w as f32 * k).round() as usize, (self.h as f32 * k).round() as usize)
    }

    /// The strongest colour in the picture, for tinting what surrounds it.
    pub fn dominant(&self) -> Color {
        let mut bins = [[0f32; 4]; 25];
        for p in self.px.iter().step_by((self.px.len() / 2048).max(1)) {
            if p >> 24 < 128 {
                continue;
            }
            let c = Color(*p).channels();
            let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            let sat = if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
            let bin = if sat < 0.18 || hi < 40.0 {
                24
            } else {
                let d = hi - lo;
                let h = if hi == c[0] {
                    (c[1] - c[2]) / d + 6.0
                } else if hi == c[1] {
                    (c[2] - c[0]) / d + 2.0
                } else {
                    (c[0] - c[1]) / d + 4.0
                };
                (h * 4.0) as usize % 24
            };
            let weight = if bin == 24 { 0.12 } else { sat * hi / 255.0 };
            for i in 0..3 {
                bins[bin][i] += c[i] * weight;
            }
            bins[bin][3] += weight;
        }
        let best = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3])).unwrap();
        if best[3] == 0.0 {
            return Color::rgb(0x6b7280);
        }
        Color::from_channels([best[0] / best[3], best[1] / best[3], best[2] / best[3], 255.0])
    }
}

/// Turn or mirror a picture, as cameras note it.
pub fn turned(p: Picture, turn: u32) -> Picture {
    if !(2..=8).contains(&turn) {
        return p;
    }
    let (w, h) = if turn >= 5 { (p.h, p.w) } else { (p.w, p.h) };
    let mut out = Picture::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match turn {
                2 => (p.w - 1 - x, y),
                3 => (p.w - 1 - x, p.h - 1 - y),
                4 => (x, p.h - 1 - y),
                5 => (y, x),
                6 => (y, p.h - 1 - x),
                7 => (p.w - 1 - y, p.h - 1 - x),
                _ => (p.w - 1 - y, x),
            };
            out.px[y * w + x] = p.px[sy * p.w + sx];
        }
    }
    out
}
