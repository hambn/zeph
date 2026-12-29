//! Decoded images, and resizing them.

use crate::{bmp, jpeg, png, svg};
use crate::canvas::Color;

/// Premultiplied ARGB pixels.
#[derive(Clone, Default)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// No picture this app shows needs more than this; larger ones are refused.
pub const MAX_PIXELS: usize = 120_000_000;

impl Picture {
    pub fn new(w: usize, h: usize) -> Picture {
        Picture { w, h, px: vec![0; w * h] }
    }

    /// Decode whichever format `data` is. `size` is how large it will be shown,
    /// which vector pictures are drawn at.
    pub fn decode(data: &[u8], size: usize) -> Option<Picture> {
        if data.starts_with(b"\x89PNG") {
            png::decode(data)
        } else if data.starts_with(&[0xff, 0xd8]) {
            jpeg::decode(data)
        } else if data.starts_with(b"BM") {
            bmp::decode(data)
        } else if data.starts_with(&[0x1f, 0x8b]) {
            svg::render(&sys::inflate::gunzip(data)?, size)
        } else {
            let head = &data[..data.len().min(4096)];
            head.windows(4).any(|w| w == b"<svg" || w == b"<?xm").then(|| svg::render(data, size))?
        }
    }

    /// Width and height without decoding the pixels.
    pub fn dimensions(data: &[u8]) -> Option<(usize, usize)> {
        if data.starts_with(b"\x89PNG") && data.len() > 24 {
            let n = |i: usize| u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) as usize;
            return Some((n(16), n(20)));
        }
        if data.starts_with(&[0xff, 0xd8]) {
            return jpeg::dimensions(data);
        }
        None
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
        let weights = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
            let ratio = from as f32 / to as f32;
            let reach = ratio.max(1.0);
            (0..to)
                .map(|i| {
                    let c = (i as f32 + 0.5) * ratio;
                    let lo = (c - reach).floor().max(0.0) as usize;
                    let hi = ((c + reach).ceil() as usize).min(from);
                    let mut v: Vec<f32> =
                        (lo..hi).map(|j| (1.0 - ((j as f32 + 0.5 - c) / reach).abs()).max(0.0)).collect();
                    let sum: f32 = v.iter().sum();
                    v.iter_mut().for_each(|x| *x /= sum.max(1e-6));
                    (lo, v)
                })
                .collect()
        };
        let (cols, rows) = (weights(self.w, w), weights(self.h, h));
        let split = |p: u32| [(p >> 24) as f32, (p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32];
        // One output row at a time, so a large photo never needs a float copy.
        let mut out = Picture::new(w, h);
        let mut lines: std::collections::VecDeque<(usize, Vec<[f32; 4]>)> = Default::default();
        for (y, (lo, ws)) in rows.iter().enumerate() {
            while lines.front().is_some_and(|l| l.0 < *lo) {
                lines.pop_front();
            }
            for j in *lo..*lo + ws.len() {
                if lines.iter().any(|l| l.0 == j) {
                    continue;
                }
                let src = &self.px[j * self.w..(j + 1) * self.w];
                let line = cols
                    .iter()
                    .map(|(lo, ws)| {
                        let mut a = [0f32; 4];
                        for (k, &w) in ws.iter().enumerate() {
                            let p = split(src[lo + k]);
                            for i in 0..4 {
                                a[i] += p[i] * w;
                            }
                        }
                        a
                    })
                    .collect();
                lines.push_back((j, line));
            }
            for x in 0..w {
                let mut a = [0f32; 4];
                for l in &lines {
                    let k = ws[l.0 - lo];
                    for i in 0..4 {
                        a[i] += l.1[x][i] * k;
                    }
                }
                let q = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
                out.px[y * w + x] = q(a[0]) << 24 | q(a[1]) << 16 | q(a[2]) << 8 | q(a[3]);
            }
        }
        out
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
