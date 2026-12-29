//! Drawing the letters, sharp at any size.

use super::{Fonts, Glyph, Line, Placed, Style};
use crate::canvas::{Canvas, Rect, rect};
use crate::path::{Matrix, Pt, Seg};

impl Fonts {
    /// Draw with the baseline at `y`. Returns the width.
    pub fn draw(&mut self, c: &mut Canvas, x: f32, y: f32, text: &str, s: Style) -> f32 {
        let line = self.layout(text, s.size, s.weight, c.scale);
        self.draw_line(c, &line, x, y, s);
        line.width / c.scale
    }

    pub fn draw_line(&mut self, c: &mut Canvas, line: &Line, x: f32, y: f32, s: Style) {
        let (ox, oy) = (x * c.scale, (y * c.scale).round() as i32);
        let px = s.size * self.grow * c.scale;
        for g in &line.glyphs {
            let gx = ox + g.x;
            if gx > c.clip.x1 as f32 || gx + px * 2.0 < c.clip.x0 as f32 {
                continue;
            }
            if self.faces[g.face as usize].has_colors(g.glyph) {
                self.draw_picture_glyph(c, g, gx, oy, px);
                continue;
            }
            let sub = ((gx - gx.floor()) * 4.0) as u32;
            let key = (px * 8.0) as u64 | (g.glyph as u64) << 16 | (g.face as u64) << 32 | (sub as u64) << 40;
            if !self.cache.contains_key(&key) {
                if self.pixels.len() > 700_000 {
                    self.cache.clear();
                    self.pixels.clear();
                }
                let made = self.rasterize(g, px, sub);
                self.cache.insert(key, made);
            }
            let m = &self.cache[&key];
            if m.w > 0 {
                let d = &self.pixels[m.at as usize..m.at as usize + m.w as usize * m.h as usize];
                c.mask(d, m.w as usize, m.h as usize, gx.floor() as i32 + m.x, oy + m.y, s.color);
            }
        }
    }

    fn rasterize(&mut self, g: &Placed, px: f32, sub: u32) -> Glyph {
        let font = &self.faces[g.face as usize];
        let k = px / font.units;
        let mut path = font.outline(g.glyph);
        // Small letters get their flat edges moved onto whole pixels, which is
        // what makes them look sharp on an ordinary screen.
        if px < 40.0 {
            let mut from = [0f32; 8];
            let mut to = [0f32; 8];
            let mut n = 0;
            for (flat, round) in font.zones {
                let at = (flat * k + if flat > 0.0 { 0.12 } else { 0.0 }).round();
                let (a, b) = if round < flat { (round, flat) } else { (flat, round) };
                if n == 0 || a * k > from[n - 1] + 0.01 {
                    from[n] = a * k;
                    to[n] = at;
                    n += 1;
                    if b > a {
                        from[n] = b * k;
                        to[n] = at;
                        n += 1;
                    }
                }
            }
            let bend = |y: f32| -> f32 {
                if n == 0 || y <= from[0] {
                    return y - from[0] + to[0];
                }
                for i in 1..n {
                    if y <= from[i] {
                        let span = from[i] - from[i - 1];
                        return if span < 1e-3 { to[i] } else { to[i - 1] + (y - from[i - 1]) / span * (to[i] - to[i - 1]) };
                    }
                }
                y - from[n - 1] + to[n - 1]
            };
            let fix = |p: &mut Pt| p.y = bend(p.y * k) / k;
            for s in &mut path.0 {
                match s {
                    Seg::Move(p) | Seg::Line(p) => fix(p),
                    Seg::Quad(a, b) => {
                        fix(a);
                        fix(b);
                    }
                    Seg::Cubic(a, b, c) => {
                        fix(a);
                        fix(b);
                        fix(c);
                    }
                    Seg::Close => {}
                }
            }
        }
        // Room on every side, as rasterize only covers positive coordinates.
        let pad = (px * 1.5).ceil();
        let m = Matrix([k, 0.0, 0.0, -k, pad + (sub as f32 + 0.5) / 4.0, pad]);
        let size = (pad * 4.0) as usize;
        let mask = path.fill(&m, false, size, size);
        let at = self.pixels.len() as u32;
        // Light text on dark needs a little more weight than coverage gives it.
        self.pixels.extend(mask.data.iter().map(|&v| {
            let t = v as f32 / 255.0;
            ((t + 0.22 * t * (1.0 - t)) * 255.0 + 0.5) as u8
        }));
        Glyph { x: mask.x - pad as i32, y: mask.y - pad as i32, w: mask.w as u16, h: mask.h as u16, at }
    }

    fn draw_picture_glyph(&mut self, c: &mut Canvas, g: &Placed, x: f32, y: i32, px: f32) {
        let key = (px * 8.0) as u64 | (g.glyph as u64) << 16 | (g.face as u64) << 32;
        if !self.pictures.contains_key(&key) {
            if self.picture_bytes > 4 << 20 {
                self.pictures.clear();
                self.picture_bytes = 0;
            }
            let made = self.faces[g.face as usize].colored(g.glyph, px).unwrap_or_default();
            self.picture_bytes += made.picture.px.len() * 4;
            self.pictures.insert(key, made);
        }
        let made = &self.pictures[&key];
        let (p, s) = (&made.picture, c.scale);
        c.picture(p, rect((x + made.x).round() / s, (y as f32 + made.y).round() / s, p.w as f32 / s, p.h as f32 / s), 0.0);
    }

    /// Centre one line in a box.
    pub fn centered(&mut self, c: &mut Canvas, r: Rect, text: &str, s: Style) {
        let w = self.width(text, s.size, s.weight);
        let y = r.y + (r.h + self.cap(s.size, s.weight)) / 2.0;
        self.draw(c, r.x + (r.w - w) / 2.0, y, text, s);
    }
}
